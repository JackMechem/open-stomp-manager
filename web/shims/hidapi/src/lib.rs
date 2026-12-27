//! WebHID, as much of `hidapi` as the Manager uses (the pedal in update mode).
use std::ffi::{CStr, CString};

use serde_json::json;
use webhost::{Frame, Stream, ask, ask_json};

#[derive(Debug)]
pub struct HidError(String);
impl std::fmt::Display for HidError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for HidError {}
type HidResult<T> = Result<T, HidError>;

pub struct DeviceInfo {
    vid: u16,
    pid: u16,
    path: CString,
}
impl DeviceInfo {
    pub fn vendor_id(&self) -> u16 {
        self.vid
    }
    pub fn product_id(&self) -> u16 {
        self.pid
    }
    pub fn path(&self) -> &CStr {
        &self.path
    }
}

pub struct HidApi(Vec<DeviceInfo>);
impl HidApi {
    pub fn new() -> HidResult<HidApi> {
        let v = ask_json("hid_list", &json!(null)).map_err(HidError)?;
        let one = |d: &serde_json::Value| {
            Some(DeviceInfo { vid: d["vid"].as_u64()? as u16, pid: d["pid"].as_u64()? as u16, path: CString::new(d["name"].as_str()?).ok()? })
        };
        Ok(HidApi(v.as_array().into_iter().flatten().filter_map(one).collect()))
    }
    pub fn device_list(&self) -> impl Iterator<Item = &DeviceInfo> {
        self.0.iter()
    }
    pub fn open_path(&self, path: &CStr) -> HidResult<HidDevice> {
        let v = ask_json("hid_open", &json!(path.to_string_lossy())).map_err(HidError)?;
        Ok(HidDevice(std::sync::Mutex::new(Stream::new(v.as_i64().unwrap_or(-1) as i32))))
    }
}

pub struct HidDevice(std::sync::Mutex<Stream>);
impl HidDevice {
    fn id(&self) -> i32 {
        self.0.lock().unwrap().id()
    }
    /// The first byte is the report ID, as in hidapi. Returns once the browser has sent it.
    pub fn write(&self, data: &[u8]) -> HidResult<usize> {
        ask("hid_write", &json!(self.id()), data).map_err(HidError)?;
        Ok(data.len())
    }
    pub fn read_timeout(&self, buf: &mut [u8], timeout: i32) -> HidResult<usize> {
        match self.0.lock().unwrap().read(timeout) {
            Frame::Data(b) => {
                let n = b.len().min(buf.len());
                buf[..n].copy_from_slice(&b[..n]);
                Ok(n)
            }
            Frame::Timeout => Ok(0),
            Frame::Ended => Err(HidError("the pedal was disconnected".into())),
        }
    }
}
impl Drop for HidDevice {
    fn drop(&mut self) {
        let _ = ask("hid_close", &json!(self.id()), &[]);
    }
}
