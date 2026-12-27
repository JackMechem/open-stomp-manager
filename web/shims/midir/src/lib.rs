//! Web MIDI, as much of `midir` as open-stomp-lib uses (a pedal on SORAN's firmware).
use std::thread::JoinHandle;

use serde_json::{Value, json};
use webhost::{Frame, Stream, ask, ask_json};

macro_rules! error {
    ($($n:ident)*) => { $(
        #[derive(Debug, Clone, PartialEq, Eq)]
        pub struct $n(String);
        impl std::fmt::Display for $n {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str(&self.0) }
        }
        impl std::error::Error for $n {}
    )* };
}
error! { InitError PortInfoError ConnectError SendError }

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Ignore {
    None,
    All,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Port {
    id: String,
    name: String,
}
pub type MidiInputPort = Port;
pub type MidiOutputPort = Port;

fn ports(kind: &str) -> Vec<Port> {
    let v = ask_json("midi_list", &json!(kind)).unwrap_or(Value::Null);
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    v.as_array().into_iter().flatten().map(|p| Port { id: text(&p["id"]), name: text(&p["name"]) }).collect()
}

pub struct MidiInput;
impl MidiInput {
    pub fn new(_: &str) -> Result<MidiInput, InitError> {
        Ok(MidiInput)
    }
    pub fn ignore(&mut self, _: Ignore) {}
    pub fn ports(&self) -> Vec<Port> {
        ports("in")
    }
    pub fn port_name(&self, p: &Port) -> Result<String, PortInfoError> {
        Ok(p.name.clone())
    }
    pub fn connect<F, T: Send + 'static>(self, port: &Port, _: &str, mut callback: F, mut data: T) -> Result<MidiInputConnection<T>, ConnectError>
    where
        F: FnMut(u64, &[u8], &mut T) + Send + 'static,
    {
        let id = ask_json("midi_in_open", &json!(port.id)).map_err(ConnectError)?.as_i64().unwrap_or(-1) as i32;
        let thread = std::thread::spawn(move || {
            let mut s = Stream::new(id);
            let start = std::time::Instant::now();
            loop {
                match s.read(-1) {
                    Frame::Data(b) => callback(start.elapsed().as_micros() as u64, &b, &mut data),
                    Frame::Timeout => {}
                    Frame::Ended => return data,
                }
            }
        });
        Ok(MidiInputConnection { id, thread: Some(thread) })
    }
}

pub struct MidiInputConnection<T> {
    id: i32,
    thread: Option<JoinHandle<T>>,
}
impl<T> Drop for MidiInputConnection<T> {
    fn drop(&mut self) {
        let _ = ask("midi_in_close", &json!(self.id), &[]);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

pub struct MidiOutput;
impl MidiOutput {
    pub fn new(_: &str) -> Result<MidiOutput, InitError> {
        Ok(MidiOutput)
    }
    pub fn ports(&self) -> Vec<Port> {
        ports("out")
    }
    pub fn port_name(&self, p: &Port) -> Result<String, PortInfoError> {
        Ok(p.name.clone())
    }
    pub fn connect(self, port: &Port, _: &str) -> Result<MidiOutputConnection, ConnectError> {
        ask("midi_out_open", &json!(port.id), &[]).map_err(ConnectError)?;
        Ok(MidiOutputConnection { id: port.id.clone() })
    }
}

pub struct MidiOutputConnection {
    id: String,
}
impl MidiOutputConnection {
    pub fn send(&mut self, message: &[u8]) -> Result<(), SendError> {
        ask("midi_send", &json!(self.id), message).map(|_| ()).map_err(SendError)
    }
}
