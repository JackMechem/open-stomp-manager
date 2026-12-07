//! Open Stomp custom firmware (private): find a pedal running it (USB serial, 1209:0001), show its
//! status and its NAM / IR slots, and import models and IRs into them. Runs beside the MIDI hub: the
//! custom firmware has no MIDI, the stock firmware no serial port, so at most one of them is connected.
//!
//! Protocol (soran-firmware-mod: apps/v7-ui/main.c, tools/oslink.py): text lines; the pedal sends a
//! `t=... dsp=... nam=... ir=...` status line every 200 ms and answers commands:
//!   `upload <len> <crc32>` → `ready`, then <len> raw bytes of a slot image → `ok upload <name>`
//!   `save <1-10>` (stores the last upload in a slot of its kind) → `ok saved ...`
//!   `delete <1-10> [ir]` → `ok deleted ...`;  `slots [ir]` → ten lines, then `ok slots`

use std::collections::HashMap;
use std::io::{ErrorKind, Read, Write};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

use crate::fw_convert;

const VID: u16 = 0x1209;
const PID: u16 = 0x0001;
const SLOTS: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Nam,
    Ir,
}

impl Kind {
    fn arg(self) -> &'static str {
        match self {
            Kind::Nam => "",
            Kind::Ir => " ir",
        }
    }
    fn what(self) -> &'static str {
        match self {
            Kind::Nam => "NAM model",
            Kind::Ir => "IR",
        }
    }
}

/// What the frontend shows (event `fw`, command `fw_snapshot`).
#[derive(Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct FwState {
    pub connected: bool,
    pub port: Option<String>,
    /// Playing now (status line), `None` when nothing is loaded.
    pub amp: Option<String>,
    pub cab: Option<String>,
    pub dsp: Option<f32>,
    pub nam_slots: Vec<Option<String>>,
    pub ir_slots: Vec<Option<String>>,
    /// The job running now ("Saving … to slot 3").
    pub busy: Option<String>,
    /// The last job's outcome.
    pub message: Option<Message>,
}

#[derive(Clone, Serialize)]
pub struct Message {
    pub text: String,
    pub error: bool,
}

pub enum Job {
    Refresh,
    /// Convert `path` and upload it; with a slot, also save it there.
    Import { kind: Kind, slot: Option<u8>, path: String, name: Option<String> },
    Delete { kind: Kind, slot: u8 },
}

pub struct Fw {
    tx: Mutex<Sender<Job>>,
    state: Arc<Mutex<FwState>>,
}

impl Fw {
    pub fn spawn(app: AppHandle) -> Fw {
        let (tx, rx) = mpsc::channel();
        let state = Arc::new(Mutex::new(FwState::default()));
        let st = state.clone();
        std::thread::Builder::new()
            .name("custom-firmware".into())
            .spawn(move || Worker { app, state: st, link: None, last_emit: None }.run(rx))
            .expect("start the custom firmware thread");
        Fw { tx: Mutex::new(tx), state }
    }

    pub fn send(&self, job: Job) {
        let _ = self.tx.lock().unwrap().send(job);
    }

    pub fn snapshot(&self) -> FwState {
        self.state.lock().unwrap().clone()
    }
}

/// The serial port of a pedal running the custom firmware, if one is plugged in.
fn find_port() -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        // sysfs: works without libudev
        let mut ttys: Vec<_> = std::fs::read_dir("/sys/class/tty").ok()?.flatten().map(|e| e.file_name()).collect();
        ttys.sort();
        for t in ttys {
            let t = t.to_string_lossy().into_owned();
            if !t.starts_with("ttyACM") {
                continue;
            }
            let Ok(dev) = std::fs::canonicalize(format!("/sys/class/tty/{t}/device")) else { continue };
            let Some(usb) = dev.parent() else { continue };
            let id = |f: &str| std::fs::read_to_string(usb.join(f)).ok().and_then(|s| u16::from_str_radix(s.trim(), 16).ok());
            if id("idVendor") == Some(VID) && id("idProduct") == Some(PID) {
                return Some(format!("/dev/{t}"));
            }
        }
        None
    }
    #[cfg(not(target_os = "linux"))]
    {
        serialport::available_ports().ok()?.into_iter().find_map(|p| match p.port_type {
            serialport::SerialPortType::UsbPort(u) if u.vid == VID && u.pid == PID => Some(p.port_name),
            _ => None,
        })
    }
}

struct Link {
    port: Box<dyn serialport::SerialPort>,
    buf: Vec<u8>,
    status: HashMap<String, String>,
}

type Io<T> = std::io::Result<T>;

impl Link {
    fn open(path: &str) -> Io<Link> {
        let port = serialport::new(path, 115_200).timeout(Duration::from_millis(30)).open()?;
        Ok(Link { port, buf: Vec::new(), status: HashMap::new() })
    }

    /// Lines other than status lines, for up to `wait`, stopping after one that starts with `until`.
    fn read(&mut self, wait: Duration, until: &[&str]) -> Io<Vec<String>> {
        let end = Instant::now() + wait;
        let mut out = Vec::new();
        let mut tmp = [0u8; 1024];
        while Instant::now() < end {
            match self.port.read(&mut tmp) {
                Ok(0) => return Err(std::io::Error::new(ErrorKind::BrokenPipe, "pedal disconnected")),
                Ok(n) => self.buf.extend_from_slice(&tmp[..n]),
                Err(e) if e.kind() == ErrorKind::TimedOut || e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
            while let Some(i) = self.buf.iter().position(|&b| b == b'\n') {
                let line = String::from_utf8_lossy(&self.buf[..i]).trim_end_matches('\r').to_string();
                self.buf.drain(..=i);
                if line.starts_with("t=") {
                    self.status = line.split_whitespace().filter_map(|kv| kv.split_once('=')).map(|(k, v)| (k.into(), v.into())).collect();
                    continue;
                }
                let done = !until.is_empty() && until.iter().any(|u| line.starts_with(u));
                out.push(line);
                if done {
                    return Ok(out);
                }
            }
        }
        Ok(out)
    }

    fn command(&mut self, text: &str, until: &[&str], wait: Duration) -> Io<Vec<String>> {
        self.port.write_all(format!("{text}\n").as_bytes())?;
        self.read(wait, until)
    }

    /// The reply line that ends a command, or an error with the pedal's message.
    fn expect(lines: Vec<String>, what: &str) -> Result<String, String> {
        match lines.last() {
            Some(l) if l.starts_with("ok") || l.starts_with("ready") => Ok(l.clone()),
            Some(l) => Err(l.trim_start_matches("err ").to_string()),
            None => Err(format!("the pedal didn't answer {what}")),
        }
    }

    fn upload(&mut self, image: &[u8]) -> Io<Result<String, String>> {
        let crc = fw_convert::crc32(image);
        let r = Self::expect(self.command(&format!("upload {} {crc}", image.len()), &["ready", "err"], Duration::from_secs(2))?, "the upload");
        if let Err(e) = r {
            return Ok(Err(e));
        }
        for chunk in image.chunks(512) {
            self.port.write_all(chunk)?;
        }
        Ok(Self::expect(self.read(Duration::from_secs(5), &["ok upload", "err"])?, "the upload"))
    }

    fn slots(&mut self, kind: Kind) -> Io<Vec<Option<String>>> {
        let mut out = vec![None; SLOTS];
        for l in self.command(&format!("slots{}", kind.arg()), &["ok slots", "err"], Duration::from_secs(3))? {
            if let Some((n, name)) = l.split_once(' ')
                && let Ok(n) = n.parse::<usize>()
                && (1..=SLOTS).contains(&n)
            {
                out[n - 1] = (name != "(empty)").then(|| name.to_string());
            }
        }
        Ok(out)
    }
}

struct Worker {
    app: AppHandle,
    state: Arc<Mutex<FwState>>,
    link: Option<Link>,
    last_emit: Option<Instant>,
}

impl Worker {
    fn run(mut self, rx: Receiver<Job>) {
        loop {
            if self.link.is_none() {
                self.connect();
            }
            let wait = if self.link.is_some() { 150 } else { 1000 };
            match rx.recv_timeout(Duration::from_millis(wait)) {
                Ok(job) => self.job(job),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            if let Some(l) = self.link.as_mut() {
                let r = l.read(Duration::from_millis(50), &[]);
                if r.is_err() {
                    self.lost();
                } else {
                    self.update_status(false);
                }
            }
        }
    }

    fn set(&self, f: impl FnOnce(&mut FwState)) {
        f(&mut self.state.lock().unwrap());
    }

    fn emit(&mut self) {
        let s = self.state.lock().unwrap().clone();
        let _ = self.app.emit("fw", s);
        self.last_emit = Some(Instant::now());
    }

    fn connect(&mut self) {
        let Some(path) = find_port() else { return };
        match Link::open(&path) {
            Ok(l) => {
                self.link = Some(l);
                self.set(|s| {
                    s.connected = true;
                    s.port = Some(path);
                    s.message = None;
                });
                self.job(Job::Refresh);
            }
            Err(e) => {
                self.set(|s| s.message = Some(Message { text: format!("Found the pedal at {path} but couldn't open it: {e}"), error: true }));
                self.emit();
            }
        }
    }

    fn lost(&mut self) {
        self.link = None;
        self.set(|s| *s = FwState::default());
        self.emit();
    }

    /// Status-line fields into the state; emitted at most twice a second unless `now`.
    fn update_status(&mut self, now: bool) {
        let Some(l) = self.link.as_ref() else { return };
        let get = |k: &str| l.status.get(k).cloned();
        let name = |v: Option<String>| v.filter(|v| v != "none" && v != "LOADFAIL").map(|v| v.replace('_', " "));
        let (amp, cab, dsp) = (name(get("nam")), name(get("ir")), get("dsp").and_then(|d| d.parse().ok()));
        self.set(|s| {
            s.amp = amp;
            s.cab = cab;
            s.dsp = dsp;
        });
        if now || self.last_emit.is_none_or(|t| t.elapsed() > Duration::from_millis(500)) {
            self.emit();
        }
    }

    fn job(&mut self, job: Job) {
        if self.link.is_none() {
            self.set(|s| s.message = Some(Message { text: "The pedal isn't connected with the custom firmware.".into(), error: true }));
            self.emit();
            return;
        }
        let r = match job {
            Job::Refresh => self.refresh().map(|_| None),
            Job::Import { kind, slot, path, name } => self.import(kind, slot, &path, name.as_deref()),
            Job::Delete { kind, slot } => {
                self.busy(format!("Emptying {} slot {}", kind.what(), slot + 1));
                self.with_link(|l| Ok(Link::expect(l.command(&format!("delete {}{}", slot + 1, kind.arg()), &["ok", "err"], Duration::from_secs(5))?, "delete")))
                    .and_then(|r| {
                        self.refresh()?;
                        Ok(Some(r.map(|_| format!("{} slot {} is empty.", kind.what(), slot + 1))))
                    })
            }
        };
        match r {
            Ok(msg) => self.set(|s| {
                s.busy = None;
                if let Some(m) = msg {
                    s.message = Some(match m {
                        Ok(t) => Message { text: t, error: false },
                        Err(t) => Message { text: t, error: true },
                    });
                }
            }),
            Err(_) => {
                self.lost();
                self.set(|s| s.message = Some(Message { text: "The pedal disconnected.".into(), error: true }));
            }
        }
        self.update_status(true);
    }

    fn busy(&mut self, text: String) {
        self.set(|s| {
            s.busy = Some(text);
            s.message = None;
        });
        self.emit();
    }

    fn with_link<T>(&mut self, f: impl FnOnce(&mut Link) -> Io<T>) -> Io<T> {
        f(self.link.as_mut().ok_or_else(|| std::io::Error::new(ErrorKind::NotConnected, "not connected"))?)
    }

    fn refresh(&mut self) -> Io<()> {
        let (nam, ir) = self.with_link(|l| Ok((l.slots(Kind::Nam)?, l.slots(Kind::Ir)?)))?;
        self.set(|s| {
            s.nam_slots = nam;
            s.ir_slots = ir;
        });
        Ok(())
    }

    /// Convert, upload, and save when a slot is given. Ok(Some(outcome)); Err only when the link broke.
    fn import(&mut self, kind: Kind, slot: Option<u8>, path: &str, name: Option<&str>) -> Io<Option<Result<String, String>>> {
        let file = std::path::Path::new(path);
        let stem = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Untitled".into());
        self.busy(format!("Converting {}", file.file_name().map(|f| f.to_string_lossy()).unwrap_or_default()));
        let converted = std::fs::read(path).map_err(|e| format!("Couldn't read {path}: {e}")).and_then(|bytes| match kind {
            Kind::Nam => serde_json::from_slice(&bytes)
                .map_err(|e| format!("Not a NAM model: {e}"))
                .and_then(|o| fw_convert::nam(&o, name, &stem)),
            Kind::Ir => fw_convert::ir(&bytes, name.unwrap_or(&stem)),
        });
        let c = match converted {
            Ok(c) => c,
            Err(e) => return Ok(Some(Err(format!("{}: {e}", file.file_name().map(|f| f.to_string_lossy()).unwrap_or_default())))),
        };
        self.busy(match slot {
            Some(n) => format!("Saving {} to {} slot {}", c.name, kind.what(), n + 1),
            None => format!("Loading {} (not saved)", c.name),
        });
        let up = self.with_link(|l| l.upload(&c.image))?;
        if let Err(e) = up {
            return Ok(Some(Err(format!("The pedal refused {}: {e}", c.name))));
        }
        let Some(n) = slot else {
            return Ok(Some(Ok(format!("Playing {} ({}). Not saved: it's gone after a power cycle.", c.name, c.description))));
        };
        let saved = self.with_link(|l| Ok(Link::expect(l.command(&format!("save {}", n + 1), &["ok saved", "err"], Duration::from_secs(10))?, "save")))?;
        self.refresh()?;
        Ok(Some(match saved {
            Ok(_) => Ok(format!("Saved {} to {} slot {} ({}).", c.name, kind.what(), n + 1, c.description)),
            Err(e) => Err(format!("Saving to slot {} failed: {e}", n + 1)),
        }))
    }
}
