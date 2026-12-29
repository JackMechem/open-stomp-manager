//! The browser side as the WebAssembly side sees it (web/host/worker.js): a blocking call with an answer, a message
//! without one, and streams of byte frames coming in.

use serde_json::Value;

#[link(wasm_import_module = "stomp_host")]
unsafe extern "C" {
    /// Ask the page for `op`; waits. Returns the answer's length, or -(length + 1) for an error text; `take` copies it.
    fn call(op: *const u8, op_len: usize, json: *const u8, json_len: usize, data: *const u8, data_len: usize) -> i32;
    fn take(into: *mut u8, len: usize);
    /// The same without an answer (and without waiting).
    fn post(op: *const u8, op_len: usize, json: *const u8, json_len: usize, data: *const u8, data_len: usize);
    /// The next frame of a stream, after at most `timeout_ms` (negative: no limit): its length, -1 when none came,
    /// -2 when the stream has ended.
    fn stream_read(stream: i32, timeout_ms: i32, into: *mut u8, cap: usize) -> i32;
}

/// Ask the page; Err is the text to show.
pub fn ask(op: &str, args: &Value, data: &[u8]) -> Result<Vec<u8>, String> {
    let a = args.to_string();
    // SAFETY: the pointers and lengths are of live slices; `take` writes exactly the length `call` gave.
    unsafe {
        let n = call(op.as_ptr(), op.len(), a.as_ptr(), a.len(), data.as_ptr(), data.len());
        let len = if n < 0 { (-(n + 1)) as usize } else { n as usize };
        let mut out = vec![0u8; len];
        if len > 0 {
            take(out.as_mut_ptr(), len);
        }
        if n < 0 { Err(String::from_utf8_lossy(&out).into_owned()) } else { Ok(out) }
    }
}

/// [`ask`], with a JSON answer.
pub fn ask_json(op: &str, args: &Value) -> Result<Value, String> {
    let b = ask(op, args, &[])?;
    if b.is_empty() { Ok(Value::Null) } else { serde_json::from_slice(&b).map_err(|e| e.to_string()) }
}

/// Tell the page something.
pub fn tell(op: &str, args: &Value, data: &[u8]) {
    let a = args.to_string();
    // SAFETY: as in `ask`.
    unsafe { post(op.as_ptr(), op.len(), a.as_ptr(), a.len(), data.as_ptr(), data.len()) }
}

pub enum Frame {
    Data(Vec<u8>),
    Timeout,
    Ended,
}

/// The largest frame the page puts into a stream.
const FRAME_MAX: usize = 128 << 10;

/// Frames coming from the page.
pub struct Stream {
    id: i32,
    buf: Vec<u8>,
}

impl Stream {
    pub fn new(id: i32) -> Stream {
        Stream { id, buf: vec![0; FRAME_MAX] }
    }
    pub fn id(&self) -> i32 {
        self.id
    }
    pub fn read(&mut self, timeout_ms: i32) -> Frame {
        // SAFETY: the buffer is ours and `cap` is its length.
        match unsafe { stream_read(self.id, timeout_ms, self.buf.as_mut_ptr(), self.buf.len()) } {
            -1 => Frame::Timeout,
            n if n < 0 => Frame::Ended,
            n => Frame::Data(self.buf[..n as usize].to_vec()),
        }
    }
}
