//! Web Serial, as much of `serialport` as the Manager uses.
use std::io::{self, Read, Write};
use std::time::Duration;

use serde_json::json;
use webhost::{Frame, Stream, ask, ask_json};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    NoDevice,
    InvalidInput,
    Unknown,
    Io(io::ErrorKind),
}
#[derive(Debug, Clone)]
pub struct Error {
    pub kind: ErrorKind,
    pub description: String,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.description)
    }
}
impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone)]
pub struct UsbPortInfo {
    pub vid: u16,
    pub pid: u16,
}
#[derive(Debug, Clone)]
pub enum SerialPortType {
    UsbPort(UsbPortInfo),
    Unknown,
}
#[derive(Debug, Clone)]
pub struct SerialPortInfo {
    pub port_name: String,
    pub port_type: SerialPortType,
}

/// The ports the user has let this page use that are plugged in.
pub fn available_ports() -> Result<Vec<SerialPortInfo>> {
    let v = ask_json("serial_list", &json!(null)).map_err(|description| Error { kind: ErrorKind::Unknown, description })?;
    Ok(v.as_array()
        .into_iter()
        .flatten()
        .map(|p| SerialPortInfo {
            port_name: p["name"].as_str().unwrap_or_default().into(),
            port_type: SerialPortType::UsbPort(UsbPortInfo { vid: p["vid"].as_u64().unwrap_or(0) as u16, pid: p["pid"].as_u64().unwrap_or(0) as u16 }),
        })
        .collect())
}

pub trait SerialPort: Read + Write + Send {
    fn write_data_terminal_ready(&mut self, on: bool) -> Result<()>;
    fn write_request_to_send(&mut self, on: bool) -> Result<()>;
}

pub struct SerialPortBuilder {
    path: String,
    baud: u32,
    timeout: Duration,
}
pub fn new(path: impl Into<String>, baud: u32) -> SerialPortBuilder {
    SerialPortBuilder { path: path.into(), baud, timeout: Duration::ZERO }
}
impl SerialPortBuilder {
    pub fn timeout(mut self, t: Duration) -> Self {
        self.timeout = t;
        self
    }
    /// (the page raises DTR and RTS as it opens the port; a port another program has open is an Io(ResourceBusy))
    pub fn open(self) -> Result<Box<dyn SerialPort>> {
        let v = ask_json("serial_open", &json!({ "name": self.path, "baud": self.baud }))
            .map_err(|description| Error { kind: ErrorKind::Io(io::ErrorKind::ResourceBusy), description })?;
        let id = v.as_i64().unwrap_or(-1) as i32;
        Ok(Box::new(Port { stream: Stream::new(id), left: Vec::new(), at: 0, timeout: self.timeout }))
    }
}

struct Port {
    stream: Stream,
    left: Vec<u8>,
    at: usize,
    timeout: Duration,
}
impl SerialPort for Port {
    fn write_data_terminal_ready(&mut self, _: bool) -> Result<()> {
        Ok(())
    }
    fn write_request_to_send(&mut self, _: bool) -> Result<()> {
        Ok(())
    }
}
impl Read for Port {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.at >= self.left.len() {
            match self.stream.read(self.timeout.as_millis() as i32) {
                Frame::Data(b) => (self.left, self.at) = (b, 0),
                Frame::Timeout => return Err(io::ErrorKind::TimedOut.into()),
                Frame::Ended => return Err(io::Error::new(io::ErrorKind::BrokenPipe, "pedal disconnected")),
            }
        }
        let n = out.len().min(self.left.len() - self.at);
        out[..n].copy_from_slice(&self.left[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }
}
impl Write for Port {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        ask("serial_write", &json!(self.stream.id()), data).map_err(|e| io::Error::new(io::ErrorKind::BrokenPipe, e))?;
        Ok(data.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
impl Drop for Port {
    fn drop(&mut self) {
        // (waits: the same port may be opened again right after)
        let _ = ask("serial_close", &json!(self.stream.id()), &[]);
    }
}
