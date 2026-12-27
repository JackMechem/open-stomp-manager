//! `fetch`, as much of `reqwest` as the Manager uses. `send` waits for the whole answer (on the caller's thread: every
//! user here has one of its own).
use std::fmt;
use std::net::IpAddr;
use std::time::Duration;

use serde_json::{Value, json};

#[derive(Debug)]
pub struct Error(String);
impl Error {
    pub fn is_timeout(&self) -> bool {
        self.0.contains("timed out")
    }
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StatusCode(u16);
impl StatusCode {
    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.0)
    }
    pub fn as_u16(&self) -> u16 {
        self.0
    }
}
impl fmt::Display for StatusCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let why = match self.0 {
            403 => " Forbidden",
            404 => " Not Found",
            429 => " Too Many Requests",
            500..=599 => " (a problem at the server)",
            _ => "",
        };
        write!(f, "{}{why}", self.0)
    }
}

#[derive(Clone)]
pub struct Client {
    timeout: Duration,
}
pub struct ClientBuilder {
    timeout: Duration,
}
impl Client {
    pub fn builder() -> ClientBuilder {
        ClientBuilder { timeout: Duration::from_secs(60) }
    }
    fn request(&self, method: &str, url: impl AsRef<str>) -> RequestBuilder {
        RequestBuilder { method: method.into(), url: url.as_ref().into(), headers: Vec::new(), body: Vec::new(), timeout: self.timeout }
    }
    pub fn get(&self, url: impl AsRef<str>) -> RequestBuilder {
        self.request("GET", url)
    }
    pub fn post(&self, url: impl AsRef<str>) -> RequestBuilder {
        self.request("POST", url)
    }
}
impl ClientBuilder {
    /// (the browser sends its own)
    pub fn user_agent(self, _: &str) -> Self {
        self
    }
    pub fn connect_timeout(self, _: Duration) -> Self {
        self
    }
    pub fn local_address(self, _: impl Into<Option<IpAddr>>) -> Self {
        self
    }
    pub fn timeout(mut self, t: Duration) -> Self {
        self.timeout = t;
        self
    }
    pub fn build(self) -> Result<Client> {
        Ok(Client { timeout: self.timeout })
    }
}

pub struct RequestBuilder {
    method: String,
    url: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    timeout: Duration,
}
impl RequestBuilder {
    pub fn header(mut self, k: &str, v: &str) -> Self {
        self.headers.push((k.into(), v.into()));
        self
    }
    pub fn bearer_auth(self, token: impl fmt::Display) -> Self {
        let v = format!("Bearer {token}");
        self.header("Authorization", &v)
    }
    pub fn body(mut self, b: impl Into<Vec<u8>>) -> Self {
        self.body = b.into();
        self
    }
    pub async fn send(self) -> Result<Response> {
        let args = json!({ "method": self.method, "url": self.url, "headers": self.headers, "timeout": self.timeout.as_millis() as u64 });
        let b = webhost::ask("fetch", &args, &self.body).map_err(Error)?;
        // the head (a line of JSON), then the body
        let cut = b.iter().position(|&c| c == b'\n').unwrap_or(b.len());
        let head: Value = serde_json::from_slice(&b[..cut]).map_err(|e| Error(e.to_string()))?;
        let bytes = b.get(cut + 1..).unwrap_or_default().to_vec();
        Ok(Response { status: StatusCode(head["status"].as_u64().unwrap_or(0) as u16), bytes })
    }
}

pub struct Response {
    status: StatusCode,
    bytes: Vec<u8>,
}
impl Response {
    pub fn status(&self) -> StatusCode {
        self.status
    }
    pub fn content_length(&self) -> Option<u64> {
        Some(self.bytes.len() as u64)
    }
    pub async fn bytes(self) -> Result<Vec<u8>> {
        Ok(self.bytes)
    }
}
