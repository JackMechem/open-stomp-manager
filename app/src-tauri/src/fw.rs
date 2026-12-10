//! Open Stomp custom firmware (private): find a pedal running it (USB serial, 1209:0001), follow its status
//! line, and drive every feature it offers over USB: live parameters, chain order, presets, settings, themes,
//! the NAM / IR slots (single and bulk import), scenes, the looper, the remote buttons and the display diagnostics.
//! Runs beside the MIDI hub: the stock firmware has no serial port, so at most one of them is connected. (From v41
//! the custom firmware also has a USB MIDI port, named "Open Stomp …": the hub's `is_stomp_port` (JME / SORAN /
//! STOMPBOX) doesn't take it for a stock pedal.)
//!
//! Protocol (soran-firmware-mod: firmware/apps/v7-ui/main.c `command()`, tools/oslink.py): text lines; the
//! pedal sends a `t=... dsp=... nam=... ir=...` status line every 200 ms and answers commands. Replies are
//! parsed in [`crate::fw_proto`]. The status line is the source of truth for the sound: an edit shows the
//! sent value from its `ok` until the next status line confirms it.
//!
//! Over Bluetooth (v48, [`crate::fw_ble`]): when no USB serial pedal is found, an "Open Stomp" BLE-MIDI device in
//! range is connected to and the same byte stream goes through SysEx, paced by the pedal's credits. The status line
//! then comes once a second and (v49) carries only the fields that changed since the last one, so it is merged into
//! the last; replies come at the module's ~1.5 KB/s, so [`Link`] waits longer for them.
//!
//! Two events go to the frontend: `fw` ([`FwState`]: connection, lists, settings, jobs) whenever it changes,
//! and `fw-status` ([`FwStatus`]) with every status line.

use std::collections::BTreeMap;
use std::io::{ErrorKind, Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

use crate::fw_ble;
use crate::fw_convert;
use crate::fw_pack;
use crate::fw_proto::{self as proto, PRESETS};

const VID: u16 = 0x1209;
const PID: u16 = 0x0001;
/// How often the settings are read again (they can change on the pedal's own Settings page). Over Bluetooth less
/// often: the reply is ~2 KB, over a second of what the module delivers (~1.5 KB/s), with the worker waiting.
const SETTINGS_EVERY: Duration = Duration::from_secs(5);
const SETTINGS_EVERY_BLE: Duration = Duration::from_secs(30);
/// Lines kept in the console.
const CONSOLE_MAX: usize = 300;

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

/// How the pedal is connected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Transport {
    Usb,
    Bluetooth,
}

impl Transport {
    /// From the port's name: Bluetooth ports are named "<name> (Bluetooth)", as the library names them.
    fn of(port: &str) -> Transport {
        if open_stomp::is_ble_port(port) { Transport::Bluetooth } else { Transport::Usb }
    }
}

/// What the frontend shows (event `fw`); the status line comes separately ([`FwStatus`]).
#[derive(Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct FwState {
    pub connected: bool,
    pub port: Option<String>,
    /// USB or Bluetooth, while connected.
    pub transport: Option<Transport>,
    /// The parameter keys the firmware knows (its `help` reply), to leave out controls an older build lacks.
    pub keys: Vec<String>,
    /// As many as the pedal has (50 before v38, 100 from v38) once read; empty before. The USB upload's
    /// entry (amp_model / cab_ir) is this count.
    pub nam_slots: Vec<Option<String>>,
    pub ir_slots: Vec<Option<String>>,
    /// 100 once read.
    pub presets: Vec<Option<String>>,
    /// Every setting (`settings` reply) and those not yet written to the pedal's flash.
    pub settings: BTreeMap<String, f64>,
    pub unsaved: Vec<String>,
    /// Theme names by number (`themes`), the last one being Custom.
    pub themes: Vec<String>,
    /// The colours of the theme in use (`theme_colors`).
    pub theme_colors: Option<proto::ThemeColors>,
    /// The MIDI CC maps (v55 `cc`: the global map, then the current preset's) and the names a CC may drive.
    pub cc_map: Vec<proto::CcEntry>,
    pub cc_targets: Vec<String>,
    /// The last upload of each kind this session (the pedal's "USB" list entry), by name.
    pub usb_nam: Option<String>,
    pub usb_ir: Option<String>,
    /// The `perf` and `perf bench` replies.
    pub perf: Option<String>,
    pub bench: Option<String>,
    pub console: Vec<ConsoleLine>,
    /// The job running now ("Saving … to slot 3"), its progress and whether it can be stopped.
    pub busy: Option<String>,
    pub progress: Option<[usize; 2]>,
    pub cancellable: bool,
    /// The last job's outcome.
    pub message: Option<Message>,
    /// What a bulk import of these packs would do (PreviewPacks), until it runs or is closed.
    pub pack_preview: Option<fw_pack::Preview>,
}

#[derive(Clone, Serialize)]
pub struct Message {
    pub text: String,
    pub error: bool,
}

#[derive(Clone, Serialize)]
pub struct ConsoleLine {
    pub sent: bool,
    pub text: String,
}

/// The latest status line, key → text (event `fw-status`), numbered.
#[derive(Clone, Serialize, Default)]
pub struct FwStatus {
    pub seq: u64,
    pub fields: BTreeMap<String, String>,
}

#[derive(Clone, Serialize)]
pub struct FwSnapshot {
    pub state: FwState,
    pub status: FwStatus,
}

/// What the frontend asks for (`fw_job`). Preset numbers and slots are 0-based here.
#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Job {
    /// Read the slots, presets, settings and themes again.
    Refresh,
    /// Convert `path` and upload it; with a slot, also save it there.
    Import { kind: Kind, slot: Option<u8>, path: String, name: Option<String> },
    /// Packs (zips, folders, files) into the next empty slots, named "Model | Variant" and skipping names
    /// already saved, as `oslink.py import` (fw_pack.rs).
    BulkImport { paths: Vec<String> },
    /// What BulkImport would do with `paths` (into `pack_preview`), without converting or sending anything.
    PreviewPacks { paths: Vec<String> },
    ClosePreview,
    Delete { kind: Kind, slot: u8 },
    /// A parameter or setting: `<key> <value>`. `value` as the firmware reads it (see fwParams.ts).
    Set { key: String, value: String },
    /// The blocks in their new order (`chain` names): a fixed chain's eight (v60e: and the Wah, when it holds it), or
    /// a free chain's (v58: up to 12, the copies and the Wah included; empty: `chain clear`).
    Chain { order: Vec<String> },
    /// The preset's chain (v58): `free` / `fixed` converts it (as Settings > Chain), `clear` empties a free one.
    ChainAction { action: String },
    LoadPreset { preset: u8 },
    /// An empty name keeps the pedal's choice (the current preset's name, else the slot's, else "Preset NN").
    SavePreset { preset: u8, name: String },
    RenamePreset { preset: u8, name: String },
    DeletePreset { preset: u8 },
    /// Edit the Custom theme (the pedal copies the theme in use first).
    ThemeColor { role: String, color: String },
    ThemeCopy,
    /// One of the current preset's scenes (v42; 0-based: `scene 1..4`).
    Scene { scene: u8 },
    /// The looper (v45): `loop a|b|undo|clear`.
    Loop { action: String },
    /// The drum machine (v51): `drums on|off` (Settings > Drums > Drums).
    Drums { on: bool },
    /// The MIDI CC maps (v55): `cc <line>`, line = set / del / clear / learn ... (fw_proto::cc_command_ok).
    Cc { line: String },
    /// Settings > Buttons (v56): `btn learn <action>|off`, `btn reset` (the sets themselves are settings: Set).
    Btn { line: String },
    /// The pedal's knob and buttons (`ui cw|ccw|press|back|hold|sys|savebtn|geqbtn|fsl|fsr|fsboth|fshold [n]`).
    Ui { action: String, count: Option<u8> },
    Perf,
    Bench { steps: u8 },
    Console { line: String },
    ClearMessage,
    /// The app is quitting: let go of the pedal (over Bluetooth: disconnect, so BlueZ isn't left holding it), then
    /// say so. Not from the frontend.
    #[serde(skip)]
    Shutdown(mpsc::Sender<()>),
}

impl Job {
    /// Jobs that a later one of the same kind makes pointless (a knob sweep, a colour being dragged).
    fn supersedes(&self, earlier: &Job) -> bool {
        match (self, earlier) {
            (Job::Set { key: a, .. }, Job::Set { key: b, .. }) => a == b,
            (Job::ThemeColor { role: a, .. }, Job::ThemeColor { role: b, .. }) => a == b,
            _ => false,
        }
    }
}

/// The serial port, or a fake pedal in the tests.
pub trait Port: Read + Write + Send {}
impl<T: Read + Write + Send + ?Sized> Port for T {}

type Io<T> = std::io::Result<T>;
/// Finds the pedal: `None` if there isn't one, else its path (a Bluetooth one ends in " (Bluetooth)") and the opened
/// port.
type Opener = Box<dyn FnMut() -> Option<(String, Io<Box<dyn Port>>)> + Send>;

enum Event {
    State(Box<FwState>),
    Status(FwStatus),
}

struct Shared {
    state: Mutex<FwState>,
    status: Mutex<FwStatus>,
    cancel: AtomicBool,
}

impl Shared {
    fn new() -> Arc<Shared> {
        Arc::new(Shared { state: Mutex::new(FwState::default()), status: Mutex::new(FwStatus::default()), cancel: AtomicBool::new(false) })
    }
}

pub struct Fw {
    tx: Mutex<mpsc::Sender<Job>>,
    shared: Arc<Shared>,
}

impl Fw {
    pub fn spawn(app: AppHandle) -> Fw {
        let (tx, rx) = mpsc::channel();
        let shared = Shared::new();
        let sink = Box::new(move |e: Event| {
            let _ = match e {
                Event::State(s) => app.emit("fw", s),
                Event::Status(s) => app.emit("fw-status", s),
            };
        });
        // Bluetooth starts (and scans, beside the hub's own link for stock pedals) the first time no USB pedal is found
        let mut ble: Option<fw_ble::Central> = None;
        let open: Opener = Box::new(move || {
            if let Some(path) = find_port() {
                let port = serialport::new(&path, 115_200)
                    .timeout(Duration::from_millis(20))
                    .open()
                    .map(|p| Box::new(p) as Box<dyn Port>)
                    .map_err(std::io::Error::other);
                return Some((path, port));
            }
            let central = ble.get_or_insert_with(fw_ble::Central::spawn);
            let port = central.find()?;
            let opened = central.open(&port);
            Some((port, opened))
        });
        let w = Worker::new(sink, open, shared.clone());
        std::thread::Builder::new().name("custom-firmware".into()).spawn(move || w.run(rx)).expect("start the custom firmware thread");
        Fw { tx: Mutex::new(tx), shared }
    }

    pub fn send(&self, job: Job) {
        let _ = self.tx.lock().unwrap().send(job);
    }

    /// Let go of the pedal before the app quits (waits up to 3 s).
    pub fn shutdown(&self) {
        let (tx, rx) = mpsc::channel();
        self.send(Job::Shutdown(tx));
        let _ = rx.recv_timeout(Duration::from_secs(3));
    }

    /// Stop a bulk import after the file being imported.
    pub fn cancel(&self) {
        self.shared.cancel.store(true, Ordering::SeqCst);
    }

    pub fn snapshot(&self) -> FwSnapshot {
        FwSnapshot { state: self.shared.state.lock().unwrap().clone(), status: self.shared.status.lock().unwrap().clone() }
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
    port: Box<dyn Port>,
    /// Bluetooth: replies take longer (see [`Link::patience`]).
    slow: bool,
    buf: Vec<u8>,
    /// The latest status line, with the values sent since then.
    status: BTreeMap<String, String>,
    /// A status line (or a sent value) not yet passed on.
    fresh: bool,
}

impl Link {
    fn new(port: Box<dyn Port>, transport: Transport) -> Link {
        Link { port, slow: transport == Transport::Bluetooth, buf: Vec::new(), status: BTreeMap::new(), fresh: false }
    }

    /// A reply's wait as USB needs it, made longer over Bluetooth: the module delivers only ~1.5 KB/s from the pedal
    /// (v49 paces its serial link to the module at that; faster, the module dropped bytes), shared with the status
    /// line. A `presets` list is ~1.5 KB (1 s), `slots` up to ~5 KB (3.5 s), `settings` ~2 KB: the lists' 4 s become
    /// 12 s, a one-line reply's 2 s 8 s.
    fn patience(&self, usb: Duration) -> Duration {
        if self.slow { usb * 2 + Duration::from_secs(4) } else { usb }
    }

    /// Lines other than status lines, for up to `wait`, stopping after one that `done` accepts.
    fn read(&mut self, wait: Duration, mut done: impl FnMut(&str) -> bool) -> Io<Vec<String>> {
        let end = Instant::now() + wait;
        let mut out = Vec::new();
        let mut tmp = [0u8; 4096];
        loop {
            while let Some(i) = self.buf.iter().position(|&b| b == b'\n') {
                let line = String::from_utf8_lossy(&self.buf[..i]).trim_end_matches('\r').to_string();
                self.buf.drain(..=i);
                if let Some(s) = proto::parse_status(&line) {
                    // over Bluetooth (v49) a line has only what changed since the last one (all of it now and then)
                    if self.slow {
                        self.status.extend(s);
                    } else {
                        self.status = s;
                    }
                    self.fresh = true;
                    continue;
                }
                if line.trim().is_empty() {
                    continue;
                }
                let stop = done(&line);
                out.push(line);
                if stop {
                    return Ok(out);
                }
            }
            if Instant::now() >= end {
                return Ok(out);
            }
            match self.port.read(&mut tmp) {
                Ok(0) => return Err(std::io::Error::new(ErrorKind::BrokenPipe, "pedal disconnected")),
                Ok(n) => self.buf.extend_from_slice(&tmp[..n]),
                Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::Interrupted | ErrorKind::WouldBlock) => {}
                Err(e) => return Err(e),
            }
        }
    }

    /// Write everything, waiting while the pedal is busy: the port's timeout (20 ms, for reads) also applies
    /// to writes, and a long batch or an upload can take longer than that to be taken.
    fn write(&mut self, data: &[u8]) -> Io<()> {
        let end = Instant::now() + Duration::from_secs(5);
        let mut at = 0;
        while at < data.len() {
            match self.port.write(&data[at..]) {
                Ok(0) => return Err(std::io::Error::new(ErrorKind::WriteZero, "pedal disconnected")),
                Ok(n) => at += n,
                Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::Interrupted | ErrorKind::WouldBlock) && Instant::now() < end => {}
                Err(e) => return Err(e),
            }
        }
        self.port.flush()
    }

    fn write_line(&mut self, text: &str) -> Io<()> {
        self.write(format!("{text}\n").as_bytes())
    }

    fn command(&mut self, text: &str, wait: Duration, done: impl FnMut(&str) -> bool) -> Io<Vec<String>> {
        // a late reply to an earlier command must not pass for this one's
        self.read(Duration::ZERO, |_| false)?;
        self.write_line(text)?;
        let wait = self.patience(wait);
        self.read(wait, done)
    }

    /// A one-line command: Ok(its `ok` line), or Err(the pedal's complaint).
    fn ask(&mut self, text: &str, wait: Duration) -> Io<Result<String, String>> {
        let lines = self.command(text, wait, proto::is_reply_end)?;
        Ok(match lines.last() {
            Some(l) if l.starts_with("ok") => Ok(l.clone()),
            Some(l) if proto::is_reply_end(l) => Err(complaint(l)),
            _ => Err(format!("the pedal didn't answer “{}”", text.split(' ').next().unwrap_or(text))),
        })
    }

    /// Send a slot image to the pedal's RAM: Ok(the name it took) or Err(its complaint).
    fn upload(&mut self, image: &[u8]) -> Io<Result<String, String>> {
        let crc = fw_convert::crc32(image);
        let lines = self.command(&format!("upload {} {crc}", image.len()), Duration::from_secs(2), |l| l.starts_with("ready") || proto::is_reply_end(l))?;
        match lines.last() {
            Some(l) if l.starts_with("ready") => {}
            Some(l) => return Ok(Err(complaint(l))),
            None => return Ok(Err("the pedal didn't answer the upload".into())),
        }
        // (Bluetooth: whole tunnel frames)
        for chunk in image.chunks(if self.slow { 4 * fw_ble::FRAME_RAW } else { 512 }) {
            self.write(chunk)?;
        }
        // over Bluetooth the writes are paced by the pedal's credits, so at most a window (1 KB) is still in flight
        // here, a tenth of a second of the module's 115200-baud link into the pedal; the reply is one short line out.
        // Still, allow for the whole image at a quarter of that rate (100 KB: 33 s), in case credits ran ahead
        let wait = if self.slow { Duration::from_secs(8) + Duration::from_millis(image.len() as u64 / 3) } else { Duration::from_secs(8) };
        let lines = self.read(wait, |l| l.starts_with("ok upload") || l.starts_with("err"))?;
        Ok(match lines.last() {
            Some(l) if l.starts_with("ok upload") => Ok(l["ok upload".len()..].trim().to_string()),
            Some(l) => Err(complaint(l)),
            None => Err("no reply after the upload".into()),
        })
    }

    /// A numbered list: `count` entries, or as many as the pedal lists (None: `slots`, 50 or 100 by version).
    fn numbered(&mut self, text: &str, count: Option<usize>) -> Io<Result<Vec<Option<String>>, String>> {
        let lines = self.command(text, Duration::from_secs(4), |l| l.starts_with("ok") || l.starts_with("err"))?;
        Ok(match lines.last() {
            Some(l) if l.starts_with("ok") => Ok(match count {
                Some(n) => proto::parse_numbered(&lines, n),
                None => proto::parse_slots(&lines),
            }),
            Some(l) if l.starts_with("err") => Err(complaint(l)),
            _ => Err(format!("the pedal didn't answer “{text}”")),
        })
    }

    /// A command whose reply is one line of its own form (`settings`, `themes`, `theme_colors`, `help`).
    fn line<T>(&mut self, text: &str, parse: impl Fn(&str) -> Option<T>) -> Io<Option<T>> {
        let lines = self.command(text, Duration::from_secs(2), |l| parse(l).is_some() || proto::is_reply_end(l))?;
        Ok(lines.last().and_then(|l| parse(l)))
    }
}

/// `err preset -3` → `preset -3`; `? frob` → a sentence.
fn complaint(line: &str) -> String {
    if let Some(c) = line.strip_prefix("? ") {
        return format!("the pedal doesn't know “{c}” (older firmware?)");
    }
    line.trim_start_matches("err").trim().to_string()
}

type Outcome = Option<Result<String, String>>;

struct Worker {
    sink: Box<dyn Fn(Event) + Send>,
    open: Opener,
    shared: Arc<Shared>,
    link: Option<Link>,
    seq: u64,
    /// (preset, edited) of the last status line, to notice saves made on the pedal.
    last_preset: Option<(String, bool)>,
    last_theme: Option<String>,
    /// The status line's `cc=` (entries in the maps): when it changes, the maps are read again.
    last_cc: Option<String>,
    cc_due: bool,
    /// The status line's `btn_learn=` (v56): when the pedal stops listening, the settings are read again.
    last_btn: Option<String>,
    settings_at: Instant,
    settings_due: Option<Instant>,
    presets_due: bool,
    slots_due: bool,
    /// A port that couldn't be opened, so the message isn't repeated every second.
    failed: Option<String>,
}

impl Worker {
    fn new(sink: Box<dyn Fn(Event) + Send>, open: Opener, shared: Arc<Shared>) -> Worker {
        Worker {
            sink,
            open,
            shared,
            link: None,
            seq: 0,
            last_preset: None,
            last_theme: None,
            last_cc: None,
            cc_due: false,
            last_btn: None,
            settings_at: Instant::now(),
            settings_due: None,
            presets_due: false,
            slots_due: false,
            failed: None,
        }
    }

    fn run(mut self, rx: Receiver<Job>) {
        loop {
            if self.link.is_none() {
                self.connect();
            }
            let wait = if self.link.is_some() { 40 } else { 1000 };
            match rx.recv_timeout(Duration::from_millis(wait)) {
                Ok(job) => {
                    let mut batch = vec![job];
                    while let Ok(j) = rx.try_recv() {
                        batch.push(j);
                    }
                    if let Some(Job::Shutdown(done)) = batch.iter().position(|j| matches!(j, Job::Shutdown(_))).map(|i| batch.swap_remove(i)) {
                        self.link = None;
                        // (the opener holds the Bluetooth link: dropping it disconnects and stops its thread)
                        self.open = Box::new(|| None);
                        let _ = done.send(());
                        return;
                    }
                    self.batch(batch);
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            self.poll(Duration::from_millis(15));
        }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, FwState> {
        self.shared.state.lock().unwrap()
    }

    fn set(&self, f: impl FnOnce(&mut FwState)) {
        f(&mut self.state());
    }

    fn emit(&self) {
        let s = Box::new(self.state().clone());
        (self.sink)(Event::State(s));
    }

    fn message(&self, r: Result<String, String>) {
        self.set(|s| {
            s.message = Some(match r {
                Ok(text) => Message { text, error: false },
                Err(text) => Message { text, error: true },
            })
        });
    }

    fn connect(&mut self) {
        let Some((path, port)) = (self.open)() else {
            self.failed = None;
            return;
        };
        match port {
            Ok(p) => {
                self.failed = None;
                let transport = Transport::of(&path);
                self.link = Some(Link::new(p, transport));
                self.last_preset = None;
                self.last_theme = None;
                self.set(|s| {
                    *s = FwState { connected: true, port: Some(path), transport: Some(transport), ..FwState::default() };
                });
                self.emit();
                self.run_job(Job::Refresh);
            }
            Err(e) => {
                if self.failed.as_deref() != Some(&path) {
                    self.message(Err(format!("Found the pedal at {path} but couldn't open it: {e}")));
                    self.emit();
                }
                self.failed = Some(path);
            }
        }
    }

    fn lost(&mut self) {
        self.link = None;
        self.set(|s| *s = FwState::default());
        *self.shared.status.lock().unwrap() = FwStatus::default();
        self.emit();
        (self.sink)(Event::Status(FwStatus::default()));
    }

    fn with_link<T>(&mut self, f: impl FnOnce(&mut Link) -> Io<T>) -> Io<T> {
        f(self.link.as_mut().ok_or_else(|| std::io::Error::new(ErrorKind::NotConnected, "not connected"))?)
    }

    /// Read what has arrived, pass on a new status line, and do the reads that are due.
    fn poll(&mut self, wait: Duration) {
        if self.link.is_none() {
            return;
        }
        if self.with_link(|l| l.read(wait, |_| false)).is_err() {
            self.lost();
            return;
        }
        self.pass_status();
        if self.due().is_err() {
            self.lost();
        }
    }

    fn pass_status(&mut self) {
        let Some(l) = self.link.as_mut() else { return };
        if !l.fresh {
            return;
        }
        l.fresh = false;
        let fields = l.status.clone();
        self.seq += 1;
        // a save on the pedal: from an edited sound to a clean one, or onto a slot we have as empty
        let preset = fields.get("preset").cloned().unwrap_or_default();
        let edited = fields.get("edited").is_some_and(|e| e == "1");
        if let Some((p, e)) = &self.last_preset {
            let n: usize = preset.parse().unwrap_or(0);
            let unknown = n >= 1 && self.state().presets.get(n - 1).is_some_and(|x| x.is_none());
            if (*p != preset && (*e || unknown)) || (*p == preset && *e && !edited) {
                self.presets_due = true;
            }
        }
        self.last_preset = Some((preset, edited));
        let theme = fields.get("theme").cloned();
        if self.last_theme.is_some() && theme != self.last_theme {
            self.settings_due = Some(Instant::now());
        }
        self.last_theme = theme;
        // (the preset's map comes with the preset: a load changes it even when the counts stay)
        let cc = fields.get("cc").map(|c| format!("{c} {}", fields.get("preset").map(String::as_str).unwrap_or("")));
        if cc.is_some() && cc != self.last_cc {
            self.cc_due = self.last_cc.is_some();
        }
        self.last_cc = cc;
        let btn = fields.get("btn_learn").cloned();
        if self.last_btn.as_deref().is_some_and(|b| b != "-") && btn.as_deref() == Some("-") {
            self.settings_due = Some(Instant::now());
        }
        self.last_btn = btn;
        let st = FwStatus { seq: self.seq, fields };
        *self.shared.status.lock().unwrap() = st.clone();
        (self.sink)(Event::Status(st));
    }

    /// Lists and settings that may have changed on the pedal.
    fn due(&mut self) -> Io<()> {
        let mut changed = false;
        if self.cc_due {
            self.cc_due = false;
            self.read_cc(false)?;
        }
        if self.presets_due {
            self.presets_due = false;
            self.read_presets()?;
            changed = true;
        }
        if self.slots_due {
            self.slots_due = false;
            self.read_slots()?;
            changed = true;
        }
        let every = if self.link.as_ref().is_some_and(|l| l.slow) { SETTINGS_EVERY_BLE } else { SETTINGS_EVERY };
        if self.settings_due.is_some_and(|t| Instant::now() >= t) || self.settings_at.elapsed() > every {
            let before = {
                let s = self.state();
                (s.settings.clone(), s.unsaved.clone())
            };
            self.read_settings()?;
            let (after, custom) = {
                let s = self.state();
                let custom = s.settings.get("theme").is_some_and(|&t| t as usize + 1 == s.themes.len());
                ((s.settings.clone(), s.unsaved.clone()), custom)
            };
            if after.0.get("theme") != before.0.get("theme") || custom {
                self.read_theme_colors()?;
                changed = true;
            }
            changed |= after != before;
        }
        if changed {
            self.emit();
        }
        Ok(())
    }

    fn read_slots(&mut self) -> Io<()> {
        let nam = self.with_link(|l| l.numbered("slots", None))?;
        let ir = self.with_link(|l| l.numbered("slots ir", None))?;
        match (nam, ir) {
            (Ok(n), Ok(i)) => self.set(|s| {
                s.nam_slots = n;
                s.ir_slots = i;
            }),
            (Err(e), _) | (_, Err(e)) => self.message(Err(format!("Couldn't read the slots: {e}"))),
        }
        Ok(())
    }

    fn read_presets(&mut self) -> Io<()> {
        match self.with_link(|l| l.numbered("presets", Some(PRESETS)))? {
            Ok(p) => self.set(|s| s.presets = p),
            Err(e) => self.message(Err(format!("Couldn't read the presets: {e}"))),
        }
        Ok(())
    }

    fn read_settings(&mut self) -> Io<()> {
        self.settings_due = None;
        self.settings_at = Instant::now();
        if let Some(st) = self.with_link(|l| l.line("settings", proto::parse_settings))? {
            self.set(|s| {
                s.settings = st.values;
                s.unsaved = st.unsaved;
            });
        }
        Ok(())
    }

    /// The CC maps (and, with `targets`, what a CC may drive). Older firmware: empty.
    fn read_cc(&mut self, targets: bool) -> Io<()> {
        let map = self.with_link(|l| l.line("cc", proto::parse_cc_list))?;
        self.set(|s| s.cc_map = map.clone().unwrap_or_default());
        if targets {
            let t = if map.is_some() { self.with_link(|l| l.line("cc targets", proto::parse_cc_targets))? } else { None };
            self.set(|s| s.cc_targets = t.unwrap_or_default());
        }
        Ok(())
    }

    fn btn(&mut self, line: &str) -> Io<Outcome> {
        if !proto::btn_command_ok(line) {
            return Ok(Some(Err(format!("Not a buttons command: {line}"))));
        }
        let r = self.with_link(|l| l.ask(&format!("btn {line}"), Duration::from_secs(2)))?;
        self.settings_due = Some(Instant::now());
        Ok(r.err().map(|e| Err(format!("The pedal didn't take it: {e}"))))
    }

    fn cc(&mut self, line: &str) -> Io<Outcome> {
        if !proto::cc_command_ok(line) {
            return Ok(Some(Err(format!("Not a CC map command: {line}"))));
        }
        let r = self.with_link(|l| l.ask(&format!("cc {line}"), Duration::from_secs(2)))?;
        self.read_cc(false)?;
        Ok(match r {
            Ok(_) => None,
            Err(e) => Some(Err(format!("The pedal didn't take it: {e}"))),
        })
    }

    fn read_theme_colors(&mut self) -> Io<()> {
        let c = self.with_link(|l| l.line("theme_colors", proto::parse_theme_colors))?;
        self.set(|s| s.theme_colors = c);
        Ok(())
    }

    fn refresh(&mut self, everything: bool) -> Io<()> {
        if everything {
            let keys = self.with_link(|l| l.line("help", proto::parse_help))?;
            self.set(|s| s.keys = keys.unwrap_or_default());
        }
        self.read_slots()?;
        self.read_presets()?;
        self.read_settings()?;
        let themes = self.with_link(|l| l.line("themes", proto::parse_themes))?;
        self.set(|s| s.themes = themes.unwrap_or_default());
        self.read_cc(true)?;
        self.read_theme_colors()
    }

    /// Jobs in the order they came, with knob sweeps collapsed; the `Set`s in a row go out together.
    fn batch(&mut self, jobs: Vec<Job>) {
        let mut keep: Vec<Job> = Vec::new();
        for j in jobs {
            keep.retain(|k| !j.supersedes(k));
            keep.push(j);
        }
        let mut sets = Vec::new();
        for j in keep {
            match j {
                Job::Set { key, value } => sets.push((key, value)),
                other => {
                    self.run_sets(std::mem::take(&mut sets));
                    self.run_job(other);
                }
            }
        }
        self.run_sets(sets);
    }

    /// Parameter and setting changes: all lines first, then their replies.
    fn run_sets(&mut self, sets: Vec<(String, String)>) {
        if sets.is_empty() || self.link.is_none() {
            return;
        }
        let (ok, bad): (Vec<_>, Vec<_>) = sets.into_iter().partition(|(k, v)| proto::valid_key(k) && proto::valid_number(v));
        if let Some((k, v)) = bad.first() {
            self.message(Err(format!("Not sent: “{}” isn't a parameter and a number.", format!("{k} {v}").escape_debug())));
            self.emit();
        }
        if ok.is_empty() {
            return;
        }
        let r = self.with_link(|l| {
            l.read(Duration::ZERO, |_| false)?;
            let text: String = ok.iter().map(|(k, v)| format!("{k} {v}\n")).collect();
            l.write(text.as_bytes())?;
            // the pedal takes one command per main-loop pass
            let mut n = 0;
            let wait = l.patience(Duration::from_millis(1500 + 40 * ok.len() as u64));
            l.read(wait, |line| {
                if proto::is_reply_end(line) {
                    n += 1;
                }
                n >= ok.len()
            })
        });
        let Ok(lines) = r else {
            self.lost();
            return;
        };
        let mut settings_changed = false;
        let mut errors = Vec::new();
        let mut answered = 0;
        for line in lines.iter().filter(|l| proto::is_reply_end(l)) {
            answered += 1;
            let Some(rest) = line.strip_prefix("ok ") else {
                errors.push(complaint(line));
                continue;
            };
            let key = rest.split_whitespace().next().unwrap_or("");
            let Some((_, v)) = ok.iter().rev().find(|(k, _)| k == key) else { continue };
            let num: f64 = v.parse().unwrap_or(0.0);
            if rest.contains("(saved in 1 s)") {
                self.set(|s| {
                    s.settings.insert(key.to_string(), num);
                    if !s.unsaved.iter().any(|u| u == key) {
                        s.unsaved.push(key.to_string());
                    }
                });
                settings_changed = true;
                self.settings_due = Some(Instant::now() + Duration::from_millis(1600));
            } else if let Some(l) = self.link.as_mut() {
                l.status.insert(key.to_string(), format!("{num:.3}"));
                l.fresh = true;
            }
        }
        if answered < ok.len() {
            errors.push(format!("the pedal didn't answer {} of {} changes", ok.len() - answered, ok.len()));
        }
        if let Some(e) = errors.first() {
            self.message(Err(format!("A change didn't go through: {e}")));
        }
        if settings_changed || !errors.is_empty() {
            self.emit();
        }
        self.pass_status();
    }

    fn busy(&mut self, text: String) {
        self.set(|s| {
            s.busy = Some(text);
            s.message = None;
        });
        self.emit();
    }

    fn run_job(&mut self, job: Job) {
        if self.link.is_none() {
            if !matches!(job, Job::ClearMessage) {
                self.message(Err("The pedal isn't connected with the custom firmware.".into()));
            }
            self.emit();
            return;
        }
        let r: Io<Outcome> = match job {
            Job::Refresh => self.refresh(true).map(|_| None),
            Job::Import { kind, slot, path, name } => self.import(kind, slot, &path, name.as_deref()),
            Job::BulkImport { paths } => self.bulk(&paths),
            Job::PreviewPacks { paths } => self.preview_packs(&paths),
            Job::ClosePreview => {
                self.set(|s| s.pack_preview = None);
                Ok(None)
            }
            Job::Delete { kind, slot } => self.delete(kind, slot),
            Job::Set { key, value } => {
                self.run_sets(vec![(key, value)]);
                Ok(None)
            }
            Job::Chain { order } => self.chain(&order),
            Job::ChainAction { action } => self.chain_action(&action),
            Job::LoadPreset { preset } => self.load_preset(preset),
            Job::SavePreset { preset, name } => self.save_preset(preset, &name),
            Job::RenamePreset { preset, name } => self.rename_preset(preset, &name),
            Job::DeletePreset { preset } => self.delete_preset(preset),
            Job::ThemeColor { role, color } => self.theme_color(&role, &color),
            Job::ThemeCopy => self.simple("theme_copy", "Copied the theme in use to Custom.").and_then(|o| {
                self.read_settings()?;
                self.read_theme_colors()?;
                Ok(o)
            }),
            Job::Scene { scene } => self.scene(scene),
            Job::Loop { action } => self.looper(&action),
            Job::Drums { on } => self.drums(on),
            Job::Cc { line } => self.cc(&line),
            Job::Btn { line } => self.btn(&line),
            Job::Ui { action, count } => self.ui(&action, count),
            Job::Perf => self.perf(),
            Job::Bench { steps } => self.bench(steps),
            Job::Console { line } => self.console(&line),
            Job::ClearMessage => {
                self.set(|s| s.message = None);
                Ok(None)
            }
            Job::Shutdown(_) => Ok(None), // (taken in `run`)
        };
        match r {
            Ok(msg) => self.set(|s| {
                s.busy = None;
                s.progress = None;
                s.cancellable = false;
                if let Some(m) = msg {
                    s.message = Some(match m {
                        Ok(text) => Message { text, error: false },
                        Err(text) => Message { text, error: true },
                    });
                }
            }),
            Err(_) => {
                self.lost();
                self.message(Err("The pedal disconnected.".into()));
            }
        }
        self.emit();
        self.pass_status();
    }

    /// A command answered with one `ok` line.
    fn simple(&mut self, cmd: &str, done: &str) -> Io<Outcome> {
        let r = self.with_link(|l| l.ask(cmd, Duration::from_secs(3)))?;
        Ok(Some(r.map(|_| done.to_string())))
    }

    fn override_status(&mut self, pairs: &[(String, String)]) {
        if let Some(l) = self.link.as_mut() {
            for (k, v) in pairs {
                l.status.insert(k.clone(), v.clone());
            }
            l.fresh = true;
        }
    }

    /// Is the current preset's chain free (v58, status `chain_free=`)?
    fn chain_free(&self) -> bool {
        self.link.as_ref().and_then(|l| l.status.get("chain_free")).and_then(|v| v.parse::<f64>().ok()).is_some_and(|v| v > 0.5)
    }

    fn chain(&mut self, order: &[String]) -> Io<Outcome> {
        let free = self.chain_free();
        if let Err(e) = proto::chain_order_ok(order, free) {
            return Ok(Some(Err(e)));
        }
        // v60e: a fixed chain holding the Wah: the pedal's `chain` takes the eight only, so they go first, then the
        // Wah's position puts it in its place
        let wah = if free { None } else { order.iter().position(|b| b == proto::CHAIN_WAH) };
        let names: Vec<&str> = order.iter().map(String::as_str).filter(|b| free || *b != proto::CHAIN_WAH).collect();
        // (`chain` with no names only reads the order)
        let cmd = if names.is_empty() { "chain clear".to_string() } else { format!("chain {}", names.join(",")) };
        let reply = match self.chain_command(&cmd)? {
            Ok(c) => c,
            Err(e) => return Ok(Some(Err(format!("The pedal refused the order: {e}")))),
        };
        if let Some(at) = wah {
            // the pedal sorts by position (then numbers them 0, 1, ...): half a step before the block after it
            let before = |n: &String| reply.order.iter().position(|b| b == n).unwrap_or(reply.order.len());
            let pos = order.get(at + 1).map_or(reply.order.len(), before) as f32 - 0.5;
            self.run_sets(vec![(format!("pos_{}", proto::CHAIN_WAH), format!("{pos:.1}"))]);
        }
        Ok(None)
    }

    fn chain_action(&mut self, action: &str) -> Io<Outcome> {
        if !proto::CHAIN_ACTIONS.contains(&action) {
            return Ok(Some(Err(format!("Not a chain command: {action}"))));
        }
        match self.chain_command(&format!("chain {action}"))? {
            Ok(_) => Ok(None),
            Err(e) => Ok(Some(Err(format!("The pedal didn't change the chain: {e}")))),
        }
    }

    /// A `chain` command; its reply (`ok chain ...`, or without the `ok` after `free` / `fixed` / `clear`) into the
    /// status: `chain_free` and every block's position (-1: not in the chain), until the next status line.
    fn chain_command(&mut self, cmd: &str) -> Io<Result<proto::ChainReply, String>> {
        let lines = self.with_link(|l| l.command(cmd, Duration::from_secs(2), |r| proto::is_reply_end(r) || proto::parse_chain(r).is_some()))?;
        let Some(last) = lines.last() else { return Ok(Err("no answer".into())) };
        let Some(c) = proto::parse_chain(last) else { return Ok(Err(complaint(last))) };
        let mut pairs: Vec<(String, String)> = Vec::new();
        if let Some(free) = c.free {
            pairs.push(("chain_free".into(), if free { "1.000" } else { "0.000" }.into()));
            for b in proto::CHAIN_COPIES.iter().chain(proto::CHAIN_NAMES.iter()).chain([&proto::CHAIN_WAH]) {
                if !c.order.iter().any(|x| x == b) {
                    pairs.push((format!("pos_{b}"), "-1.000".into()));
                }
            }
        }
        pairs.extend(c.order.iter().enumerate().map(|(i, b)| (format!("pos_{b}"), format!("{i}.000"))));
        self.override_status(&pairs);
        Ok(Ok(c))
    }

    fn drums(&mut self, on: bool) -> Io<Outcome> {
        let cmd = if on { "drums on" } else { "drums off" };
        match self.with_link(|l| l.ask(cmd, Duration::from_secs(2)))? {
            Ok(_) => {
                self.override_status(&[("drums".into(), if on { "1" } else { "0" }.into())]);
                Ok(None)
            }
            Err(e) => Ok(Some(Err(format!("The drums didn't {}: {e}", if on { "start" } else { "stop" })))),
        }
    }

    fn load_preset(&mut self, p: u8) -> Io<Outcome> {
        let n = p as usize + 1;
        if n > PRESETS {
            return Ok(Some(Err(format!("There are only {PRESETS} presets."))));
        }
        match self.with_link(|l| l.ask(&format!("preset {n}"), Duration::from_secs(3)))? {
            Ok(_) => {
                self.override_status(&[("preset".into(), n.to_string()), ("edited".into(), "0".into())]);
                self.last_preset = Some((n.to_string(), false));
                Ok(None)
            }
            Err(e) => Ok(Some(Err(format!("Couldn't load preset {n}: {}", preset_error(&e))))),
        }
    }

    fn save_preset(&mut self, p: u8, name: &str) -> Io<Outcome> {
        let n = p as usize + 1;
        if n > PRESETS {
            return Ok(Some(Err(format!("There are only {PRESETS} presets."))));
        }
        let name = proto::clean_name(name);
        let cmd = if name.is_empty() { format!("preset_save {n}") } else { format!("preset_save {n} {name}") };
        match self.with_link(|l| l.ask(&cmd, Duration::from_secs(5)))? {
            Ok(line) => {
                // "ok saved N name"
                let saved = line.splitn(4, ' ').nth(3).unwrap_or(&name).to_string();
                self.set(|s| {
                    if let Some(x) = s.presets.get_mut(p as usize) {
                        *x = Some(saved.clone());
                    }
                });
                self.override_status(&[("preset".into(), n.to_string()), ("edited".into(), "0".into())]);
                self.last_preset = Some((n.to_string(), false));
                Ok(Some(Ok(format!("Saved preset {n}: {saved}."))))
            }
            Err(e) => Ok(Some(Err(format!("Couldn't save preset {n}: {}", preset_error(&e))))),
        }
    }

    fn rename_preset(&mut self, p: u8, name: &str) -> Io<Outcome> {
        let n = p as usize + 1;
        let name = proto::clean_name(name);
        if name.is_empty() {
            return Ok(Some(Err("A preset needs a name.".into())));
        }
        match self.with_link(|l| l.ask(&format!("preset_name {n} {name}"), Duration::from_secs(5)))? {
            Ok(line) => {
                let renamed = line.splitn(4, ' ').nth(3).unwrap_or(&name).to_string();
                self.set(|s| {
                    if let Some(x) = s.presets.get_mut(p as usize) {
                        *x = Some(renamed.clone());
                    }
                });
                Ok(Some(Ok(format!("Preset {n} is now “{renamed}”."))))
            }
            Err(e) => Ok(Some(Err(format!("Couldn't rename preset {n}: {}", preset_error(&e))))),
        }
    }

    fn delete_preset(&mut self, p: u8) -> Io<Outcome> {
        let n = p as usize + 1;
        match self.with_link(|l| l.ask(&format!("preset_delete {n}"), Duration::from_secs(5)))? {
            Ok(_) => {
                self.set(|s| {
                    if let Some(x) = s.presets.get_mut(p as usize) {
                        *x = None;
                    }
                });
                let current = self.link.as_ref().and_then(|l| l.status.get("preset").cloned());
                if current.as_deref() == Some(n.to_string().as_str()) {
                    self.override_status(&[("preset".into(), "0".into())]);
                }
                Ok(Some(Ok(format!("Preset {n} deleted."))))
            }
            Err(e) => Ok(Some(Err(format!("Couldn't delete preset {n}: {}", preset_error(&e))))),
        }
    }

    fn theme_color(&mut self, role: &str, color: &str) -> Io<Outcome> {
        let (Some(hex), true) = (proto::clean_hex(color), proto::THEME_ROLES.contains(&role)) else {
            return Ok(Some(Err(format!("Not a theme colour: {role} {color}"))));
        };
        match self.with_link(|l| l.ask(&format!("theme_color {role} {hex}"), Duration::from_secs(2)))? {
            Ok(_) => {
                self.read_theme_colors()?;
                self.settings_due = Some(Instant::now() + Duration::from_millis(1600));
                // the theme is now Custom (the last one), saved in a second
                let custom = self.state().themes.len().saturating_sub(1);
                self.set(|s| {
                    s.settings.insert("theme".into(), custom as f64);
                });
                Ok(None)
            }
            Err(e) => Ok(Some(Err(format!("The pedal refused the colour: {e}")))),
        }
    }

    /// Switch scenes in place (nothing loads; the values change on the next status line). Edits go to the scene in use;
    /// a save stores all four.
    fn scene(&mut self, c: u8) -> Io<Outcome> {
        let n = c as usize + 1;
        if n > proto::SCENES {
            return Ok(Some(Err(format!("A preset has {} scenes.", proto::SCENES))));
        }
        match self.with_link(|l| l.ask(&format!("scene {n}"), Duration::from_secs(2)))? {
            Ok(line) => {
                // "ok scene N"
                let now = line.rsplit(' ').next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(n);
                self.override_status(&[("scene".into(), now.to_string())]);
                Ok(None)
            }
            Err(e) => Ok(Some(Err(format!("Couldn't switch to scene {n}: {e}")))),
        }
    }

    /// A looper command; its state comes back on the status line (`loop=`, `loop_len_ms=`, `loop_pos_ms=`, `loop_undo=`).
    fn looper(&mut self, action: &str) -> Io<Outcome> {
        if !proto::LOOP_ACTIONS.contains(&action) {
            return Ok(Some(Err(format!("Not a looper command: {action}"))));
        }
        match self.with_link(|l| l.ask(&format!("loop {action}"), Duration::from_secs(2)))? {
            // "ok loop" or "ok loop (nothing to do)" (undo with nothing to undo, clear when empty, ...)
            Ok(line) if line.contains("nothing to do") => Ok(Some(Ok("The looper had nothing to do.".into()))),
            Ok(_) => Ok(None),
            Err(e) => Ok(Some(Err(format!("The looper didn't take it: {e}")))),
        }
    }

    fn ui(&mut self, action: &str, count: Option<u8>) -> Io<Outcome> {
        if !proto::UI_ACTIONS.contains(&action) {
            return Ok(Some(Err(format!("Not a pedal control: {action}"))));
        }
        let cmd = match count {
            Some(n) if n > 1 && (action == "cw" || action == "ccw") => format!("ui {action} {}", n.min(20)),
            _ => format!("ui {action}"),
        };
        let r = self.with_link(|l| l.ask(&cmd, Duration::from_secs(2)))?;
        Ok(r.err().map(Err))
    }

    fn perf(&mut self) -> Io<Outcome> {
        match self.with_link(|l| l.ask("perf", Duration::from_secs(2)))? {
            Ok(line) => {
                self.set(|s| s.perf = Some(line.trim_start_matches("ok perf").trim().to_string()));
                Ok(None)
            }
            Err(e) => Ok(Some(Err(format!("perf: {e}")))),
        }
    }

    fn bench(&mut self, steps: u8) -> Io<Outcome> {
        let n = steps.clamp(2, 200);
        self.busy(format!("Timing {n} screen redraws on the pedal"));
        match self.with_link(|l| l.ask(&format!("perf bench {n}"), Duration::from_secs(60)))? {
            Ok(line) => {
                self.set(|s| s.bench = Some(line.trim_start_matches("ok bench").trim().to_string()));
                Ok(None)
            }
            Err(e) => Ok(Some(Err(format!("perf bench: {e}")))),
        }
    }

    fn console(&mut self, line: &str) -> Io<Outcome> {
        let cmd = match proto::clean_console(line) {
            Ok(c) => c,
            Err(e) => return Ok(Some(Err(e))),
        };
        let lines = self.with_link(|l| {
            l.command(&cmd, Duration::from_secs(4), |r| {
                proto::is_reply_end(r)
                    || proto::parse_settings(r).is_some()
                    || proto::parse_themes(r).is_some()
                    || proto::parse_theme_colors(r).is_some()
                    || proto::parse_chain(r).is_some()
                    || r.starts_with("params:")
                    || r.starts_with("flash id")
            })
        })?;
        self.set(|s| {
            s.console.push(ConsoleLine { sent: true, text: cmd.clone() });
            if lines.is_empty() {
                s.console.push(ConsoleLine { sent: false, text: "(no reply)".into() });
            }
            s.console.extend(lines.into_iter().map(|text| ConsoleLine { sent: false, text }));
            let over = s.console.len().saturating_sub(CONSOLE_MAX);
            s.console.drain(..over);
        });
        // it may have changed anything
        self.presets_due = true;
        self.slots_due = true;
        self.settings_due = Some(Instant::now());
        Ok(None)
    }

    fn delete(&mut self, kind: Kind, slot: u8) -> Io<Outcome> {
        self.busy(format!("Emptying {} slot {}", kind.what(), slot + 1));
        let r = self.with_link(|l| l.ask(&format!("delete {}{}", slot + 1, kind.arg()), Duration::from_secs(5)))?;
        self.read_slots()?;
        Ok(Some(r.map(|_| format!("{} slot {} is empty.", kind.what(), slot + 1))))
    }

    fn slots_of(&self, kind: Kind) -> Vec<Option<String>> {
        let s = self.state();
        match kind {
            Kind::Nam => s.nam_slots.clone(),
            Kind::Ir => s.ir_slots.clone(),
        }
    }

    /// Upload a converted file, and save it when a slot is given: Ok(()) or Err(why not).
    fn put(&mut self, kind: Kind, c: &fw_convert::Converted, slot: Option<u8>) -> Io<Result<(), String>> {
        let mut r = self.with_link(|l| l.upload(&c.image))?;
        if matches!(&r, Err(e) if e == "no reply after the upload") {
            // once in a while the pedal stays silent (seen on a pack import; the retry worked): it may still be
            // waiting for bytes, and gives up after 3 s of silence ("err upload timeout"): let that pass, then again
            self.with_link(|l| l.read(Duration::from_secs(4), |x| x.starts_with("err")).map(|_| ()))?;
            r = self.with_link(|l| l.upload(&c.image))?;
        }
        let took = match r {
            Ok(name) => name,
            Err(e) => return Ok(Err(format!("the pedal refused {}: {e}", c.name))),
        };
        self.set(|s| match kind {
            Kind::Nam => s.usb_nam = Some(took.clone()),
            Kind::Ir => s.usb_ir = Some(took.clone()),
        });
        let Some(n) = slot else { return Ok(Ok(())) };
        let saved = self.with_link(|l| l.ask(&format!("save {}", n + 1), Duration::from_secs(10)))?;
        Ok(saved.map(|_| ()).map_err(|e| format!("saving to slot {} failed: {e}", n + 1)))
    }

    /// Convert, upload, and save when a slot is given. Ok(Some(outcome)); Err only when the link broke.
    fn import(&mut self, kind: Kind, slot: Option<u8>, path: &str, name: Option<&str>) -> Io<Outcome> {
        let file = Path::new(path);
        let fname = file.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
        let count = self.slots_of(kind).len();
        if slot.is_some_and(|n| count > 0 && n as usize >= count) {
            return Ok(Some(Err(format!("There are {count} slots per kind."))));
        }
        self.busy(format!("Converting {fname}"));
        let c = match convert(kind, file, name) {
            Ok(c) => c,
            Err(e) => return Ok(Some(Err(format!("{fname}: {e}")))),
        };
        self.busy(match slot {
            Some(n) => format!("Saving {} to {} slot {}", c.name, kind.what(), n + 1),
            None => format!("Loading {} (not saved)", c.name),
        });
        let r = self.put(kind, &c, slot)?;
        if slot.is_some() {
            self.read_slots()?;
        }
        Ok(Some(match (r, slot) {
            (Err(e), _) => Err(capitalise(&e)),
            (Ok(()), None) => Ok(format!("Playing {} ({}). Not saved: it's gone after a power cycle.", c.name, c.description)),
            (Ok(()), Some(n)) => Ok(format!("Saved {} to {} slot {} ({}).", c.name, kind.what(), n + 1, c.description)),
        }))
    }

    fn preview_packs(&mut self, paths: &[String]) -> Io<Outcome> {
        self.busy("Looking through the packs".into());
        self.read_slots()?;
        let (nam, ir) = (self.slots_of(Kind::Nam), self.slots_of(Kind::Ir));
        let pv = fw_pack::preview(paths, &nam, &ir);
        if pv.items.is_empty() {
            let why = pv.notes.first().cloned().unwrap_or_else(|| "No .nam or .wav files there.".into());
            return Ok(Some(Err(why)));
        }
        self.set(|s| s.pack_preview = Some(pv));
        Ok(None)
    }

    fn bulk(&mut self, paths: &[String]) -> Io<Outcome> {
        let mut notes = Vec::new();
        let items = fw_pack::plan(&fw_pack::collect(paths, &mut notes));
        self.set(|s| s.pack_preview = None);
        if items.is_empty() {
            return Ok(Some(Err(notes.first().cloned().unwrap_or_else(|| "No .nam or .wav files there.".into()))));
        }
        self.shared.cancel.store(false, Ordering::SeqCst);
        self.read_slots()?;
        let total = items.len();
        let (mut saved, mut skipped, mut failed, mut full) = (0, 0, 0, 0);
        let mut quiet = 0; // IRs saved with leading silence trimmed
        let mut problems: Vec<String> = Vec::new();
        let mut stopped = false;
        for (i, p) in items.iter().enumerate() {
            if self.shared.cancel.load(Ordering::SeqCst) {
                stopped = true;
                break;
            }
            // the file's own name ("pack.zip:dir/x.wav" -> x.wav)
            let file = Path::new(p.display.rsplit(':').next().unwrap_or(&p.display));
            let fname = file.file_name().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
            let stem = file.file_stem().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
            let kind = p.kind;
            self.set(|s| {
                s.busy = Some(format!("Importing {} of {total}: {}", i + 1, p.name));
                s.progress = Some([i, total]);
                s.cancellable = true;
                s.message = None;
            });
            self.emit();
            let c = match p.source.read().and_then(|b| convert_bytes(kind, &b, Some(&p.name), &stem)) {
                Ok(c) => c,
                Err(e) => {
                    failed += 1;
                    problems.push(format!("{fname}: {e}"));
                    continue;
                }
            };
            let slots = self.slots_of(kind);
            if slots.iter().any(|s| s.as_deref() == Some(c.name.as_str())) {
                skipped += 1;
                continue;
            }
            let Some(free) = slots.iter().position(Option::is_none) else {
                full += 1;
                continue;
            };
            match self.put(kind, &c, Some(free as u8))? {
                Ok(()) => {
                    saved += 1;
                    quiet += usize::from(c.skip > 0);
                    self.set(|s| {
                        let list = match kind {
                            Kind::Nam => &mut s.nam_slots,
                            Kind::Ir => &mut s.ir_slots,
                        };
                        if let Some(x) = list.get_mut(free) {
                            *x = Some(c.name.clone());
                        }
                    });
                }
                Err(e) => {
                    failed += 1;
                    problems.push(format!("{fname}: {e}"));
                }
            }
        }
        self.read_slots()?;
        let mut text = format!("Imported {saved} of {total}");
        if quiet > 0 {
            text += &format!(" ({quiet} IR{} with leading silence trimmed)", if quiet == 1 { "" } else { "s" });
        }
        if skipped > 0 {
            text += &format!(", {skipped} already on the pedal");
        }
        if full > 0 {
            text += &format!(", {full} didn't fit (every slot of their kind is used)");
        }
        if failed > 0 {
            text += &format!(", {failed} failed ({}{})", problems[0], if problems.len() > 1 { ", …" } else { "" });
        }
        text += if stopped { ". Stopped." } else { "." };
        Ok(Some(if saved == 0 && (failed > 0 || full > 0) { Err(text) } else { Ok(text) }))
    }
}

fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// The pedal's preset errors are flash driver codes; say what they mean where it's clear.
fn preset_error(e: &str) -> String {
    if e.contains("flash not ready") {
        "the pedal's flash isn't available".into()
    } else if e.contains("scenes change too many values") {
        // v42: scenes 2..4 are stored as their differences from scene 1, in the room keys[] leaves in the record
        "scenes 2–4 differ from scene 1 in more values than a preset can hold. Make them differ less, then save again (the preset is unchanged).".into()
    } else {
        e.to_string()
    }
}

fn convert(kind: Kind, file: &Path, name: Option<&str>) -> Result<fw_convert::Converted, String> {
    let stem = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Untitled".into());
    let bytes = std::fs::read(file).map_err(|e| format!("couldn't read it: {e}"))?;
    convert_bytes(kind, &bytes, name, &stem)
}

/// A file's bytes (`stem`: its name without the extension, the fallback name), as oslink.file_image.
fn convert_bytes(kind: Kind, bytes: &[u8], name: Option<&str>, stem: &str) -> Result<fw_convert::Converted, String> {
    let name = name.filter(|n| !n.is_empty());
    match kind {
        Kind::Nam => serde_json::from_slice(bytes).map_err(|e| format!("not a NAM model: {e}")).and_then(|o| fw_convert::nam(&o, name, stem)),
        Kind::Ir => fw_convert::ir(bytes, name.unwrap_or(stem)),
    }
}

/// A fake pedal speaking the firmware's protocol, in the formats main.c writes, for the worker's tests.
#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::path::PathBuf;

    #[derive(Default)]
    struct Sim {
        /// Bytes the pedal sends.
        out: VecDeque<u8>,
        line: Vec<u8>,
        /// Commands received, in order.
        got: Vec<String>,
        params: BTreeMap<String, f64>,
        settings: BTreeMap<String, f64>,
        unsaved: Vec<String>,
        presets: Vec<Option<String>>,
        nam: Vec<Option<String>>,
        ir: Vec<Option<String>>,
        /// An upload being received: (length, crc, bytes so far).
        upload: Option<(usize, u32, Vec<u8>)>,
        last_upload: Option<(u32, String)>,
        theme: usize,
        /// The current scene (0-based) and whether the scenes hold more values than a preset can.
        scene: usize,
        scenes_full: bool,
        unplugged: bool,
        /// The CC maps (v55), as the `cc` reply lists them ("g,20,delay_mix,0,100").
        cc: Vec<String>,
        /// The chain's blocks in order (v58: free when params has chain_free=1).
        chain: Vec<String>,
    }

    const THEMES: &str = " 0=Midnight,1=Graphite,2=Ocean,3=Forest,4=Ember,5=Violet,6=Amber Terminal,7=Slate,8=Custom";

    impl Sim {
        /// A v38 pedal (100 slots per kind).
        fn new() -> Sim {
            Sim::with_slots(100)
        }

        /// `slots`: 50 for v37 and before, 100 from v38.
        fn with_slots(slots: usize) -> Sim {
            let chain = proto::CHAIN_NAMES.map(String::from).to_vec();
            let mut s = Sim { presets: vec![None; PRESETS], nam: vec![None; slots], ir: vec![None; slots], chain, ..Sim::default() };
            for (k, v) in [("gate", 1.0), ("gate_thresh", -60.0), ("drive", 0.3), ("amp_model", 0.0), ("eq_type", 0.0), ("pos_gate", 0.0)] {
                s.params.insert(k.into(), v);
            }
            for (k, v) in [("charge_usb", 0.0), ("theme", 0.0), ("in_trim", 0.0), ("geq", 0.0), ("geq_lcut", 20.0), ("tc_bg", 790034.0)] {
                s.settings.insert(k.into(), v);
            }
            s.presets[0] = Some("Clean".into());
            s.presets[6] = Some("Big Muff Lead".into());
            s.nam[0] = Some("SVT-VR Normal".into());
            s.ir[2] = Some("Ampeg 8x10".into());
            s
        }

        fn say(&mut self, text: &str) {
            self.out.extend(text.as_bytes());
            self.out.extend(b"\r\n");
        }

        fn status(&mut self, extra: &str) {
            let mut l = String::from("t=12.0 dsp=40.0 max=50.0 late=0 ovl=0 rate=48000 ui=home:0");
            for (k, v) in &self.params {
                l += &format!(" {k}={v:.3}");
            }
            l += &format!(" theme={} {extra} nam=SVT-VR_Normal ir=none", self.theme);
            self.say(&l);
        }

        fn numbered(&mut self, list: Vec<Option<String>>, ok: &str) {
            for (i, n) in list.iter().enumerate() {
                let l = format!("{} {}", i + 1, n.as_deref().unwrap_or("(empty)"));
                self.say(&l);
            }
            self.say(ok);
        }

        /// main.c `command()`, in brief.
        fn command(&mut self, c: &str) {
            self.got.push(c.to_string());
            let mut w = c.splitn(2, ' ');
            let (cmd, rest) = (w.next().unwrap_or(""), w.next().unwrap_or("").trim());
            if let (Some(v), true) = (self.params.get_mut(cmd), !rest.is_empty()) {
                *v = rest.parse().unwrap();
                return self.say(&format!("ok {cmd}"));
            }
            if let (Some(v), true) = (self.settings.get_mut(cmd), !rest.is_empty()) {
                *v = rest.parse().unwrap();
                self.unsaved.push(cmd.into());
                return self.say(&format!("ok {cmd} (saved in 1 s)"));
            }
            let num = |s: &str| s.split(' ').next().and_then(|n| n.parse::<usize>().ok());
            match cmd {
                "help" => self.say("params: gate gate_thresh drive amp_model eq_type pos_gate <v> | chain [gate,drive,...] | ui cw|ccw|press|back|hold|sys|savebtn|geqbtn|fsl|fsr [n]"),
                "settings" => {
                    let mut l = String::from("settings");
                    for (k, v) in &self.settings {
                        l += &format!(" {k}={v:.3}{}", if self.unsaved.contains(k) { " (not saved yet)" } else { "" });
                    }
                    self.say(&l);
                }
                "themes" => self.say(THEMES),
                "cc" if rest.is_empty() => {
                    let g = self.cc.iter().filter(|e| e.starts_with('g')).count();
                    let l = format!("cc n={g}/{} {}", self.cc.len() - g, self.cc.join(" "));
                    self.say(l.trim_end());
                }
                "cc" if rest == "targets" => self.say("cc targets gate drive delay_mix volume"),
                "cc" if rest.starts_with("set ") => {
                    let w: Vec<&str> = rest.split(' ').collect();
                    let (lo, hi) = if w.len() >= 6 { (w[4], w[5]) } else { ("0", "100") };
                    self.cc.push(format!("{},{},{},{lo},{hi}", w[1], w[2], w[3]));
                    self.say("ok cc set");
                }
                "theme_colors" => self.say("theme Midnight bg=080C10 panel=181C21 sel=293142 accent=FFB231 text=EFEBEF dim=949CAD off=4A5562 track=101418 gate=default od=default amp=default cab=default eq=default mod=default delay=default rev=default"),
                "theme_color" => {
                    self.theme = 8;
                    let role = rest.split(' ').next().unwrap().to_string();
                    self.say(&format!("ok theme_color {role} (Custom theme, saved in 1 s)"))
                }
                "presets" => self.numbered(self.presets.clone(), "ok presets"),
                "slots" if rest == "ir" => self.numbered(self.ir.clone(), "ok slots"),
                "slots" => self.numbered(self.nam.clone(), "ok slots"),
                "preset" => match num(rest) {
                    Some(n @ 1..=100) if self.presets[n - 1].is_some() => {
                        let l = format!("ok loaded {n} {}", self.presets[n - 1].clone().unwrap());
                        self.say(&l)
                    }
                    Some(1..=100) => self.say("err preset -2"),
                    _ => self.say("err preset 1..100"),
                },
                "preset_save" if self.scenes_full => self.say("err preset: the scenes change too many values"),
                "preset_save" | "preset_name" => {
                    let n = num(rest).unwrap();
                    let name = rest.split_once(' ').map(|x| x.1.trim().to_string()).unwrap_or_default();
                    let name = if name.is_empty() { self.presets[n - 1].clone().unwrap_or(format!("Preset {n:02}")) } else { name };
                    self.presets[n - 1] = Some(name.clone());
                    self.say(&format!("ok {} {n} {name}", if cmd == "preset_save" { "saved" } else { "renamed" }));
                }
                "preset_delete" => {
                    let n = num(rest).unwrap();
                    self.presets[n - 1] = None;
                    self.say(&format!("ok deleted {n}"));
                }
                // v58: `chain [free|fixed|clear|a,b,...]`; the conversions and clear answer without "ok"
                "chain" => {
                    let mut free = self.params.get("chain_free").is_some_and(|v| *v > 0.5);
                    let mut ok = "";
                    match rest {
                        "free" | "fixed" => {
                            free = rest == "free";
                            if !free {
                                self.chain = proto::CHAIN_NAMES.map(String::from).to_vec();
                            }
                            self.params.insert("chain_free".into(), if free { 1.0 } else { 0.0 });
                        }
                        "clear" if free => self.chain.clear(),
                        "clear" | "" => {}
                        list => {
                            let mut o: Vec<String> = list.split(',').map(String::from).collect();
                            if (!free && (o.len() != 8 || o.iter().any(|b| b == "wah"))) || o.len() > 12 {
                                return self.say("err chain: all 8 of gate drive amp cab eq mod delay rev, once each");
                            }
                            // v60e: a fixed chain's Wah keeps its position: after the block now there
                            if let Some(at) = self.chain.iter().position(|b| b == "wah").filter(|_| !free) {
                                o.insert((at + 1).min(o.len()), "wah".into());
                            }
                            self.chain = o;
                            ok = "ok ";
                        }
                    }
                    let l = format!("{ok}chain {} {}", if free { "free" } else { "fixed" }, self.chain.join(","));
                    self.say(l.trim_end());
                }
                "drums" if rest == "on" || rest == "off" => self.say(&format!("ok drums {rest}")),
                "upload" => {
                    let mut p = rest.split(' ');
                    let len: usize = p.next().unwrap().parse().unwrap();
                    let crc: u32 = p.next().unwrap().parse().unwrap();
                    self.upload = Some((len, crc, Vec::new()));
                    self.say("ready");
                }
                "save" => {
                    let n = num(rest).unwrap();
                    let Some((kind, name)) = self.last_upload.clone() else { return self.say("err nothing uploaded (oslink load first)") };
                    let count = self.nam.len();
                    if !(1..=count).contains(&n) {
                        return self.say(&format!("err slot 1..{count}"));
                    }
                    let list = if kind == 2 { &mut self.ir } else { &mut self.nam };
                    list[n - 1] = Some(name.clone());
                    self.say(&format!("ok saved {}{n} {name}", if kind == 2 { "ir " } else { "" }));
                }
                "delete" => {
                    let n = num(rest).unwrap();
                    let ir = rest.ends_with("ir");
                    if !(1..=self.nam.len()).contains(&n) {
                        return self.say(&format!("err slot 1..{}", self.nam.len()));
                    }
                    if ir {
                        self.ir[n - 1] = None
                    } else {
                        self.nam[n - 1] = None
                    }
                    self.say(&format!("ok deleted {}{n} (empty)", if ir { "ir " } else { "" }));
                }
                "ui" => self.say("ok ui"),
                "loop" => match rest {
                    "a" | "b" => self.say("ok loop"),
                    "undo" | "clear" => self.say("ok loop (nothing to do)"),
                    _ => self.say("? loop a|b|undo|clear"),
                },
                "scene" => match num(rest) {
                    Some(n @ 1..=4) => {
                        self.scene = n - 1;
                        self.say(&format!("ok scene {n}"))
                    }
                    _ => self.say("? scene 1..4|next|prev"),
                },
                "perf" if rest.starts_with("bench") => self.say("ok bench n=20 draw_ms avg 4.1 max 6.0 send_ms avg 2.0 max 3.1 total_ms avg 6.1 dsp_max=55.0 ovl=0 fb_mem=3 dly_mem=3 lcd_dma=on(works) lcd_diff=on"),
                "perf" => self.say("ok perf fb_mem=3 dly_mem=3 lcd_dma=on(works) lcd_diff=on"),
                _ => self.say(&format!("? {c}")),
            }
        }

        fn take(&mut self, data: &[u8]) {
            for &b in data {
                if let Some((len, crc, buf)) = self.upload.as_mut() {
                    buf.push(b);
                    if buf.len() == *len {
                        let (crc, buf) = (*crc, std::mem::take(buf));
                        self.upload = None;
                        if fw_convert::crc32(&buf) != crc {
                            self.say("err upload crc");
                        } else if &buf[..4] != b"OSSB" {
                            self.say("err upload header");
                        } else {
                            let kind = u32::from_le_bytes(buf[8..12].try_into().unwrap());
                            let name: String = buf[24..72].iter().take_while(|&&c| c != 0).map(|&c| c as char).collect();
                            self.last_upload = Some((kind, name.clone()));
                            self.say(&format!("ok upload {name}"));
                        }
                    }
                    continue;
                }
                if b == b'\n' {
                    let l = String::from_utf8(std::mem::take(&mut self.line)).unwrap();
                    self.command(l.trim_end_matches('\r'));
                } else {
                    self.line.push(b);
                }
            }
        }
    }

    #[derive(Clone)]
    struct Fake(Arc<Mutex<Sim>>);

    impl Read for Fake {
        fn read(&mut self, buf: &mut [u8]) -> Io<usize> {
            let mut s = self.0.lock().unwrap();
            if s.unplugged {
                return Ok(0);
            }
            if s.out.is_empty() {
                drop(s);
                std::thread::sleep(Duration::from_millis(1));
                return Err(ErrorKind::TimedOut.into());
            }
            let n = buf.len().min(s.out.len());
            for b in buf.iter_mut().take(n) {
                *b = s.out.pop_front().unwrap();
            }
            Ok(n)
        }
    }

    impl Write for Fake {
        fn write(&mut self, buf: &[u8]) -> Io<usize> {
            self.0.lock().unwrap().take(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> Io<()> {
            Ok(())
        }
    }

    struct Rig {
        w: Worker,
        sim: Arc<Mutex<Sim>>,
        events: Arc<Mutex<Vec<Event>>>,
    }

    fn rig() -> Rig {
        rig_with(Sim::new())
    }

    fn rig_with(sim: Sim) -> Rig {
        let sim = Arc::new(Mutex::new(sim));
        let fake = Fake(sim.clone());
        let events = Arc::new(Mutex::new(Vec::new()));
        let ev = events.clone();
        let mut w = Worker::new(
            Box::new(move |e| ev.lock().unwrap().push(e)),
            Box::new(move || Some(("/dev/ttyACM9".into(), Ok(Box::new(fake.clone()) as Box<dyn Port>)))),
            Shared::new(),
        );
        w.connect();
        Rig { w, sim, events }
    }

    impl Rig {
        fn got(&self) -> Vec<String> {
            std::mem::take(&mut self.sim.lock().unwrap().got)
        }
        fn state(&self) -> FwState {
            self.w.state().clone()
        }
        fn status(&mut self, extra: &str) {
            self.sim.lock().unwrap().status(extra);
            self.w.poll(Duration::from_millis(20));
        }
        fn last_status(&self) -> BTreeMap<String, String> {
            self.w.shared.status.lock().unwrap().fields.clone()
        }
    }

    fn set(k: &str, v: &str) -> Job {
        Job::Set { key: k.into(), value: v.into() }
    }

    #[test]
    fn connecting_reads_the_pedal() {
        let r = rig();
        assert_eq!(r.got(), ["help", "slots", "slots ir", "presets", "settings", "themes", "cc", "cc targets", "theme_colors"]);
        let s = r.state();
        assert!(s.connected);
        assert_eq!(s.port.as_deref(), Some("/dev/ttyACM9"));
        assert_eq!(s.transport, Some(Transport::Usb));
        assert_eq!(s.keys, ["gate", "gate_thresh", "drive", "amp_model", "eq_type", "pos_gate"]);
        assert_eq!(s.nam_slots.len(), 100); // v38
        assert_eq!(s.ir_slots.len(), 100);
        assert_eq!(s.nam_slots[0].as_deref(), Some("SVT-VR Normal"));
        assert_eq!(s.ir_slots[2].as_deref(), Some("Ampeg 8x10"));
        assert_eq!(s.presets.len(), 100);
        assert_eq!(s.presets[6].as_deref(), Some("Big Muff Lead"));
        assert_eq!(s.settings["geq_lcut"], 20.0);
        assert_eq!(s.themes.len(), 9);
        assert_eq!(s.theme_colors.as_ref().unwrap().name, "Midnight");
    }

    #[test]
    fn jobs_come_from_the_frontend_as_json() {
        let j: Job = serde_json::from_str(r#"{"type":"set","key":"drive","value":"0.5"}"#).unwrap();
        assert!(matches!(j, Job::Set { .. }));
        let j: Job = serde_json::from_str(r#"{"type":"savePreset","preset":3,"name":"x"}"#).unwrap();
        assert!(matches!(j, Job::SavePreset { preset: 3, .. }));
        let j: Job = serde_json::from_str(r#"{"type":"import","kind":"ir","slot":null,"path":"/a.wav","name":null}"#).unwrap();
        assert!(matches!(j, Job::Import { kind: Kind::Ir, slot: None, .. }));
        let j: Job = serde_json::from_str(r#"{"type":"bulkImport","paths":["/x"]}"#).unwrap();
        assert!(matches!(j, Job::BulkImport { .. }));
        let j: Job = serde_json::from_str(r#"{"type":"ui","action":"fsl","count":null}"#).unwrap();
        assert!(matches!(j, Job::Ui { .. }));
    }

    #[test]
    fn status_lines_are_passed_on() {
        let mut r = rig();
        r.events.lock().unwrap().clear();
        r.status("preset=7 edited=0");
        let st = r.last_status();
        assert_eq!(st["gate_thresh"], "-60.000");
        assert_eq!(st["preset"], "7");
        assert!(r.events.lock().unwrap().iter().any(|e| matches!(e, Event::Status(s) if s.seq == 1)));
        // over USB every line is whole: it replaces the last
        r.sim.lock().unwrap().say("t=13.0 drive=0.500");
        r.w.poll(Duration::from_millis(20));
        let st = r.last_status();
        assert_eq!(st.len(), 2);
        assert_eq!(st["drive"], "0.500");
    }

    #[test]
    fn knob_sweeps_collapse() {
        let mut r = rig();
        r.got();
        r.w.batch(vec![set("drive", "0.1"), set("gate_thresh", "-50"), set("drive", "0.2"), set("drive", "0.35")]);
        assert_eq!(r.got(), ["gate_thresh -50", "drive 0.35"]);
        // the sent values show until the next status line
        assert_eq!(r.last_status()["drive"], "0.350");
        assert_eq!(r.last_status()["gate_thresh"], "-50.000");
        assert_eq!(r.sim.lock().unwrap().params["drive"], 0.35);
    }

    #[test]
    fn settings_changes() {
        let mut r = rig();
        r.got();
        r.w.batch(vec![set("in_trim", "-3")]);
        assert_eq!(r.got(), ["in_trim -3"]);
        let s = r.state();
        assert_eq!(s.settings["in_trim"], -3.0);
        assert_eq!(s.unsaved, ["in_trim"]);
    }

    #[test]
    fn nothing_odd_is_sent() {
        let mut r = rig();
        r.got();
        r.w.batch(vec![set("drive\npreset_delete 1", "0"), set("drive", "1e9"), Job::Console { line: "upload 10 0".into() }]);
        assert!(r.got().is_empty());
        assert!(r.state().message.unwrap().error);
    }

    #[test]
    fn unknown_keys_are_reported() {
        let mut r = rig();
        r.w.batch(vec![set("frob", "1")]);
        let m = r.state().message.unwrap();
        assert!(m.error && m.text.contains("frob"), "{}", m.text);
    }

    #[test]
    fn presets() {
        let mut r = rig();
        r.got();
        r.w.batch(vec![Job::LoadPreset { preset: 6 }]);
        assert_eq!(r.got(), ["preset 7"]);
        assert_eq!(r.last_status()["preset"], "7");
        r.w.batch(vec![Job::SavePreset { preset: 9, name: "  Café Fuzz ".into() }]);
        assert_eq!(r.got(), ["preset_save 10 Caf? Fuzz"]);
        assert_eq!(r.state().presets[9].as_deref(), Some("Caf? Fuzz"));
        r.w.batch(vec![Job::RenamePreset { preset: 9, name: "Fuzz".into() }]);
        assert_eq!(r.got(), ["preset_name 10 Fuzz"]);
        assert_eq!(r.state().presets[9].as_deref(), Some("Fuzz"));
        r.w.batch(vec![Job::SavePreset { preset: 0, name: String::new() }]);
        assert_eq!(r.got(), ["preset_save 1"]);
        r.w.batch(vec![Job::DeletePreset { preset: 9 }]);
        assert_eq!(r.got(), ["preset_delete 10"]);
        assert_eq!(r.state().presets[9], None);
        r.w.batch(vec![Job::LoadPreset { preset: 9 }]);
        assert!(r.state().message.unwrap().error);
    }

    #[test]
    fn scenes() {
        let mut r = rig();
        r.status("scene=1 scene_vals=0 preset=7 edited=0");
        r.got();
        r.w.batch(vec![Job::Scene { scene: 2 }]);
        assert_eq!(r.got(), ["scene 3"]);
        assert_eq!(r.sim.lock().unwrap().scene, 2);
        assert_eq!(r.last_status()["scene"], "3");
        r.w.batch(vec![Job::Scene { scene: 4 }]);
        assert!(r.got().is_empty(), "there are four");
        assert!(r.state().message.unwrap().error);
        let j: Job = serde_json::from_str(r#"{"type":"scene","scene":0}"#).unwrap();
        assert!(matches!(j, Job::Scene { scene: 0 }));
        // scenes 2..4 changing more than a preset record holds: the pedal refuses the save, the preset is untouched
        r.sim.lock().unwrap().scenes_full = true;
        r.w.batch(vec![Job::SavePreset { preset: 6, name: "Big Muff Lead".into() }]);
        assert_eq!(r.got(), ["preset_save 7 Big Muff Lead"]);
        let m = r.state().message.unwrap();
        assert!(m.error && m.text.contains("differ from scene 1"), "{}", m.text);
        assert_eq!(r.state().presets[6].as_deref(), Some("Big Muff Lead"));
    }

    #[test]
    fn cc_map() {
        let mut r = rig();
        assert_eq!(r.state().cc_targets, ["gate", "drive", "delay_mix", "volume"]);
        r.got();
        r.w.batch(vec![Job::Cc { line: "set g 20 delay_mix 10 90".into() }]);
        assert!(r.state().message.is_none());
        assert_eq!(r.state().cc_map, [proto::CcEntry { preset: false, cc: 20, target: Some("delay_mix".into()), lo: 10, hi: 90 }]);
        r.w.batch(vec![Job::Cc { line: "set g 20 x\npreset_delete 1".into() }]);
        assert!(r.state().message.unwrap().error);
        assert_eq!(r.got(), ["cc set g 20 delay_mix 10 90", "cc"], "only plain cc commands go out, then the map is read");
        let j: Job = serde_json::from_str(r#"{"type":"cc","line":"learn on"}"#).unwrap();
        assert!(matches!(j, Job::Cc { .. }));
    }

    #[test]
    fn looper() {
        let mut r = rig();
        r.status("loop=empty loop_len_ms=0 loop_pos_ms=0 loop_undo=0");
        assert_eq!(r.last_status()["loop"], "empty");
        r.got();
        r.w.batch(vec![Job::Loop { action: "a".into() }]);
        assert!(r.state().message.is_none());
        r.w.batch(vec![Job::Loop { action: "undo".into() }]);
        assert!(!r.state().message.unwrap().error, "nothing to undo isn't an error");
        r.w.batch(vec![Job::Loop { action: "reboot".into() }]);
        assert!(r.state().message.unwrap().error);
        assert_eq!(r.got(), ["loop a", "loop undo"], "only the four commands go out");
        let j: Job = serde_json::from_str(r#"{"type":"loop","action":"clear"}"#).unwrap();
        assert!(matches!(j, Job::Loop { .. }));
    }

    #[test]
    fn a_save_on_the_pedal_rereads_the_presets() {
        let mut r = rig();
        r.status("preset=7 edited=1");
        r.got();
        r.sim.lock().unwrap().presets[6] = Some("Renamed On Pedal".into());
        r.status("preset=7 edited=0");
        assert_eq!(r.got(), ["presets"]);
        assert_eq!(r.state().presets[6].as_deref(), Some("Renamed On Pedal"));
        // plain preset changes don't
        r.status("preset=1 edited=0");
        assert!(r.got().is_empty());
    }

    #[test]
    fn chain_order() {
        let mut r = rig();
        r.got();
        let order: Vec<String> = ["gate", "amp", "drive", "cab", "eq", "mod", "delay", "rev"].map(String::from).to_vec();
        r.w.batch(vec![Job::Chain { order }]);
        assert_eq!(r.got(), ["chain gate,amp,drive,cab,eq,mod,delay,rev"]);
        assert_eq!(r.last_status()["pos_amp"], "1.000");
        assert_eq!(r.last_status()["pos_drive"], "2.000");
        assert_eq!(r.last_status()["chain_free"], "0.000");
        r.w.batch(vec![Job::Chain { order: vec!["gate".into()] }]);
        assert!(r.got().is_empty(), "a fixed chain has the eight");
        assert!(r.state().message.unwrap().error);
    }

    #[test]
    fn fixed_chain_with_the_wah() {
        let mut r = rig();
        r.got();
        {
            let mut s = r.sim.lock().unwrap();
            s.chain.insert(0, "wah".into());
            s.params.insert("pos_wah".into(), 0.0);
        }
        let v = |s: &str| s.split(',').map(String::from).collect::<Vec<_>>();
        // the eight go as `chain` (it takes no Wah in a fixed chain), then the Wah half a step before the Amp
        r.w.batch(vec![Job::Chain { order: v("gate,drive,wah,amp,cab,eq,mod,delay,rev") }]);
        assert_eq!(r.got(), ["chain gate,drive,amp,cab,eq,mod,delay,rev", "pos_wah 2.5"]);
        assert!(r.state().message.is_none(), "{:?}", r.state().message.map(|m| m.text));
        let s = r.last_status();
        assert_eq!((s["pos_drive"].as_str(), s["pos_wah"].as_str(), s["pos_amp"].as_str()), ("2.000", "2.500", "3.000"));
        // last: after every block
        r.w.batch(vec![Job::Chain { order: v("gate,drive,amp,cab,eq,mod,delay,rev,wah") }]);
        assert_eq!(r.got(), ["chain gate,drive,amp,cab,eq,mod,delay,rev", "pos_wah 8.5"]);
        // the eight alone (Wah in fixed chains off): no position sent
        r.sim.lock().unwrap().chain.retain(|b| b != "wah");
        r.w.batch(vec![Job::Chain { order: v("gate,amp,drive,cab,eq,mod,delay,rev") }]);
        assert_eq!(r.got(), ["chain gate,amp,drive,cab,eq,mod,delay,rev"]);
        assert_eq!(r.last_status()["pos_wah"], "-1.000", "not in the chain");
    }

    #[test]
    fn free_chain() {
        let mut r = rig();
        r.got();
        r.w.batch(vec![Job::ChainAction { action: "free".into() }]);
        r.status("");
        assert_eq!(r.got(), ["chain free"]);
        assert!(r.state().message.is_none(), "the reply has no ok: {:?}", r.state().message.map(|m| m.text));
        assert_eq!(r.last_status()["chain_free"], "1.000");
        // a free chain: copies, any count up to 12
        let order: Vec<String> = ["amp", "cab", "delay2", "delay"].map(String::from).to_vec();
        r.w.batch(vec![Job::Chain { order }]);
        assert_eq!(r.got(), ["chain amp,cab,delay2,delay"]);
        let s = r.last_status();
        assert_eq!((s["pos_amp"].as_str(), s["pos_delay2"].as_str(), s["pos_delay"].as_str()), ("0.000", "2.000", "3.000"));
        assert_eq!((s["pos_gate"].as_str(), s["pos_rev2"].as_str()), ("-1.000", "-1.000"), "not in the chain");
        r.w.batch(vec![Job::Chain { order: vec!["amp".into(), "rev3".into()] }]);
        assert!(r.got().is_empty() && r.state().message.unwrap().error);
        // emptied: `chain` alone only reads, so `chain clear`
        r.w.batch(vec![Job::ClearMessage, Job::Chain { order: vec![] }]);
        assert_eq!(r.got(), ["chain clear"]);
        assert!(r.state().message.is_none());
        assert_eq!(r.last_status()["pos_amp"], "-1.000");
        // back to fixed: the eight
        r.w.batch(vec![Job::ChainAction { action: "fixed".into() }, Job::ChainAction { action: "reboot".into() }]);
        assert_eq!(r.got(), ["chain fixed"], "only free / fixed / clear go out");
        assert_eq!(r.last_status()["chain_free"], "0.000");
        assert_eq!(r.last_status()["pos_rev"], "7.000");
        let j: Job = serde_json::from_str(r#"{"type":"chainAction","action":"clear"}"#).unwrap();
        assert!(matches!(j, Job::ChainAction { .. }));
    }

    #[test]
    fn drums() {
        let mut r = rig();
        r.got();
        r.w.batch(vec![Job::Drums { on: true }]);
        assert_eq!(r.got(), ["drums on"]);
        assert_eq!(r.last_status()["drums"], "1");
        assert!(r.state().message.is_none());
        let j: Job = serde_json::from_str(r#"{"type":"drums","on":false}"#).unwrap();
        assert!(matches!(j, Job::Drums { on: false }));
    }

    #[test]
    fn theme_colours() {
        let mut r = rig();
        r.got();
        r.w.batch(vec![
            Job::ThemeColor { role: "accent".into(), color: "#112233".into() },
            Job::ThemeColor { role: "accent".into(), color: "#a0b0c0".into() },
        ]);
        assert_eq!(r.got(), ["theme_color accent A0B0C0", "theme_colors"]);
        assert_eq!(r.state().settings["theme"], 8.0);
    }

    fn wav(dir: &Path, name: &str) -> PathBuf {
        wav_of(dir, name, 480)
    }

    /// `n` samples long.
    fn wav_of(dir: &Path, name: &str, n: usize) -> PathBuf {
        // 48 kHz mono 16-bit: a decaying impulse
        let samples: Vec<i16> = (0..n).map(|i| (16000.0 * (-(i as f32) / (n as f32 / 12.0)).exp() * if i % 2 == 0 { 1.0 } else { -0.5 }) as i16).collect();
        let data: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        let mut w = b"RIFF".to_vec();
        w.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        w.extend_from_slice(&16u32.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&48000u32.to_le_bytes());
        w.extend_from_slice(&96000u32.to_le_bytes());
        w.extend_from_slice(&2u16.to_le_bytes());
        w.extend_from_slice(&16u16.to_le_bytes());
        w.extend_from_slice(b"data");
        w.extend_from_slice(&(data.len() as u32).to_le_bytes());
        w.extend_from_slice(&data);
        let p = dir.join(name);
        std::fs::write(&p, w).unwrap();
        p
    }

    fn tempdir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("osm-fw-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn import_into_a_slot() {
        let dir = tempdir("one");
        let f = wav(&dir, "My Cab.wav");
        let mut r = rig();
        r.got();
        r.w.batch(vec![Job::Import { kind: Kind::Ir, slot: Some(99), path: f.to_string_lossy().into(), name: None }]);
        let got = r.got();
        assert!(got[0].starts_with("upload "), "{got:?}");
        assert_eq!(&got[1..], ["save 100", "slots", "slots ir"]);
        let s = r.state();
        assert_eq!(s.ir_slots[99].as_deref(), Some("My Cab"));
        assert_eq!(s.usb_ir.as_deref(), Some("My Cab"));
        assert!(!s.message.unwrap().error);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_v37_pedal_has_50_slots() {
        let dir = tempdir("v37");
        let f = wav(&dir, "My Cab.wav");
        let mut r = rig_with(Sim::with_slots(50));
        assert_eq!(r.state().nam_slots.len(), 50);
        assert_eq!(r.state().ir_slots.len(), 50);
        r.got();
        r.w.batch(vec![Job::Import { kind: Kind::Ir, slot: Some(50), path: f.to_string_lossy().into(), name: None }]);
        assert!(r.got().is_empty(), "nothing sent for a slot it doesn't have");
        assert_eq!(r.state().message.unwrap().text, "There are 50 slots per kind.");
        // a bulk import fills its 50 and reports the rest
        let many: Vec<String> = (0..52).map(|i| wav(&dir, &format!("C{i:02}.wav")).to_string_lossy().into_owned()).collect();
        r.w.batch(vec![Job::BulkImport { paths: many }]);
        let s = r.state();
        assert!(s.ir_slots.iter().all(Option::is_some));
        let m = s.message.unwrap().text;
        assert!(m.starts_with("Imported 49 of 52, 3 didn't fit"), "{m}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn bulk_import() {
        let dir = tempdir("bulk");
        let cabs = dir.join("Cabs");
        std::fs::create_dir_all(cabs.join("more")).unwrap();
        let single = wav(&dir, "Ampeg 8x10.wav"); // already in IR slot 3
        wav(&cabs, "B.wav");
        wav(&cabs.join("more"), "C.WAV");
        std::fs::write(cabs.join("notes.txt"), "x").unwrap();
        std::fs::write(cabs.join("broken.nam"), "{").unwrap();
        // a zip pack with one top folder (dropped) and a long model name
        let ir = std::fs::read(&single).unwrap();
        let zp = dir.join("pack.zip");
        let mut z = zip::ZipWriter::new(std::fs::File::create(&zp).unwrap());
        for m in ["Mesa Rectifier 4x12 Oversized/V30 SM57 lite.wav", "Mesa Rectifier 4x12 Oversized/V30 R121 lite.wav"] {
            z.start_file(m, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(&ir).unwrap();
        }
        z.finish().unwrap();
        let paths: Vec<String> = [single, cabs, zp].iter().map(|p| p.to_string_lossy().into_owned()).collect();

        let mut r = rig();
        r.got();
        r.w.batch(vec![Job::PreviewPacks { paths: paths.clone() }]);
        let pv = r.state().pack_preview.unwrap();
        let names: Vec<(&str, &str, Option<usize>)> = pv.items.iter().map(|i| (i.name.as_str(), i.action, i.slot)).collect();
        assert_eq!(
            names,
            [
                ("Ampeg 8x10", "skip", Some(2)),
                ("broken", "save", Some(1)), // NAM slot 1 is taken
                ("Cabs | B", "save", Some(0)),
                ("Cabs | more C", "save", Some(1)),
                ("Mesa Rectifier 4x12 Oversized | R121", "save", Some(3)),
                ("Mesa Rectifier 4x12 Oversized | SM57", "save", Some(4)),
            ]
        );
        assert!(r.got().iter().all(|c| !c.starts_with("upload")), "a preview sends nothing");

        r.w.batch(vec![Job::BulkImport { paths }]);
        let s = r.state();
        assert!(s.pack_preview.is_none());
        assert_eq!(s.ir_slots[2].as_deref(), Some("Ampeg 8x10"));
        assert_eq!(s.ir_slots[0].as_deref(), Some("Cabs | B"));
        assert_eq!(s.ir_slots[1].as_deref(), Some("Cabs | more C"));
        assert_eq!(s.ir_slots[3].as_deref(), Some("Mesa Rectifier 4x12 Oversized | R121"));
        assert_eq!(s.ir_slots[4].as_deref(), Some("Mesa Rectifier 4x12 Oversized | SM57"));
        let m = s.message.unwrap();
        assert!(m.text.starts_with("Imported 4 of 6, 1 already on the pedal, 1 failed (broken.nam"), "{}", m.text);
        let saves: Vec<String> = r.got().into_iter().filter(|c| c.starts_with("save ")).collect();
        assert_eq!(saves, ["save 1", "save 2", "save 4", "save 5"]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn remote_and_diagnostics() {
        let mut r = rig();
        r.got();
        r.w.batch(vec![
            Job::Ui { action: "cw".into(), count: Some(3) },
            Job::Ui { action: "fsl".into(), count: None },
            Job::Ui { action: "fshold".into(), count: None },
            Job::Ui { action: "reboot".into(), count: None },
            Job::Perf,
            Job::Bench { steps: 20 },
        ]);
        assert_eq!(r.got(), ["ui cw 3", "ui fsl", "ui fshold", "perf", "perf bench 20"]);
        let s = r.state();
        assert_eq!(s.perf.as_deref(), Some("fb_mem=3 dly_mem=3 lcd_dma=on(works) lcd_diff=on"));
        assert!(s.bench.unwrap().starts_with("n=20 draw_ms"));
    }

    #[test]
    fn console() {
        let mut r = rig();
        r.got();
        r.w.batch(vec![Job::Console { line: "presets".into() }, Job::Console { line: "frob".into() }]);
        let s = r.state();
        assert_eq!(s.console[0].text, "presets");
        assert_eq!(s.console[101].text, "ok presets");
        assert_eq!(s.console.last().unwrap().text, "? frob");
    }

    /// The same fake pedal behind the Bluetooth tunnel (fw_ble), its module taking 64 bytes a turn.
    struct OverBle {
        sim: Arc<Mutex<Sim>>,
        module: Arc<Mutex<fw_ble::tests::FakeModule>>,
    }

    impl fw_ble::Midi for OverBle {
        fn send(&mut self, msg: Vec<u8>) -> Io<()> {
            self.module.lock().unwrap().frame_in(&msg);
            Ok(())
        }
        fn recv(&mut self, _wait: Duration) -> Io<Option<Vec<u8>>> {
            let mut m = self.module.lock().unwrap();
            let mut s = self.sim.lock().unwrap();
            if s.unplugged {
                return Err(std::io::Error::new(ErrorKind::BrokenPipe, "the Bluetooth connection dropped"));
            }
            let got = m.take();
            s.take(&got);
            let text: Vec<u8> = s.out.drain(..).collect();
            m.say(&text);
            Ok(m.deliver(100))
        }
    }

    /// A v50 pedal (numbered text).
    fn ble_rig() -> (Rig, Arc<Mutex<fw_ble::tests::FakeModule>>) {
        ble_rig_with(fw_ble::tests::FakeModule::new(5000, 64).v50())
    }

    fn ble_rig_with(module: fw_ble::tests::FakeModule) -> (Rig, Arc<Mutex<fw_ble::tests::FakeModule>>) {
        let sim = Arc::new(Mutex::new(Sim::new()));
        let module = Arc::new(Mutex::new(module));
        let events = Arc::new(Mutex::new(Vec::new()));
        let (ev, s, m) = (events.clone(), sim.clone(), module.clone());
        let mut w = Worker::new(
            Box::new(move |e| ev.lock().unwrap().push(e)),
            Box::new(move || {
                let mut p = fw_ble::TunnelPort::new(OverBle { sim: s.clone(), module: m.clone() });
                p.start().unwrap();
                Some(("Open Stomp (Bluetooth)".into(), Ok(Box::new(p) as Box<dyn Port>)))
            }),
            Shared::new(),
        );
        w.connect();
        (Rig { w, sim, events }, module)
    }

    #[test]
    fn text_lost_over_bluetooth_is_sent_again() {
        // the link loses a frame of the NAM slot list and damages one of the IR list: both asked for again
        let mut m = fw_ble::tests::FakeModule::new(0, 64).v50();
        m.drop_with = vec![b"\r\n50 "];
        m.corrupt_with = vec![b"Ampeg 8x10"];
        let (r, module) = ble_rig_with(m);
        assert_eq!(r.got(), ["help", "slots", "slots ir", "presets", "settings", "themes", "cc", "cc targets", "theme_colors"]);
        let s = r.state();
        assert!(s.message.is_none(), "{:?}", s.message.map(|m| m.text));
        assert_eq!(s.nam_slots.len(), 100);
        assert_eq!(s.ir_slots.len(), 100);
        assert_eq!(s.ir_slots[2].as_deref(), Some("Ampeg 8x10"));
        assert_eq!(s.presets[6].as_deref(), Some("Big Muff Lead"));
        assert_eq!(s.themes.len(), 9);
        let m = module.lock().unwrap();
        assert_eq!(m.asked.len(), 2, "{:?}", m.asked);
        assert!(m.drop_with.is_empty() && m.corrupt_with.is_empty());
    }

    #[test]
    fn status_lines_merge_over_bluetooth() {
        let (mut r, _) = ble_rig();
        r.status("preset=7 edited=0"); // a whole line
        assert_eq!(r.last_status()["preset"], "7");
        // v49: a line with only what changed is merged into the last one
        r.sim.lock().unwrap().say("t=13.0 drive=0.500 edited=1");
        r.w.poll(Duration::from_millis(20));
        let st = r.last_status();
        assert_eq!((st["t"].as_str(), st["drive"].as_str(), st["edited"].as_str()), ("13.0", "0.500", "1"));
        assert_eq!((st["preset"].as_str(), st["gate_thresh"].as_str(), st["nam"].as_str()), ("7", "-60.000", "SVT-VR_Normal"));
        assert_eq!(r.w.shared.status.lock().unwrap().seq, 2);
    }

    #[test]
    fn over_bluetooth() {
        let (mut r, module) = ble_rig();
        // the empty frame that starts the tunnel puts nothing into the pedal's line reader
        assert_eq!(r.got(), ["help", "slots", "slots ir", "presets", "settings", "themes", "cc", "cc targets", "theme_colors"]);
        let s = r.state();
        assert_eq!((s.port.as_deref(), s.transport), (Some("Open Stomp (Bluetooth)"), Some(Transport::Bluetooth)));
        assert_eq!(s.nam_slots.len(), 100);
        assert_eq!(s.presets[6].as_deref(), Some("Big Muff Lead"));
        assert!(r.w.link.as_ref().unwrap().slow);
        let ser = serde_json::to_value(&s).unwrap();
        assert_eq!(ser["transport"], "bluetooth");

        r.status("preset=7 edited=0");
        assert_eq!(r.last_status()["preset"], "7");
        r.w.batch(vec![set("drive", "0.35"), set("gate_thresh", "-50")]);
        assert_eq!(r.got(), ["drive 0.35", "gate_thresh -50"]);

        // an upload several windows long, paced by the credits
        let dir = tempdir("ble");
        let f = wav_of(&dir, "My Cab.wav", 4800);
        r.w.batch(vec![Job::Import { kind: Kind::Ir, slot: Some(4), path: f.to_string_lossy().into(), name: None }]);
        let got = r.got();
        let len: u64 = got[0].split(' ').nth(1).unwrap().parse().unwrap();
        assert!(len > 4 * fw_ble::WINDOW, "{len}");
        assert_eq!(&got[1..], ["save 5", "slots", "slots ir"]);
        assert_eq!(r.state().ir_slots[4].as_deref(), Some("My Cab"));
        assert!(!r.state().message.unwrap().error);
        let m = module.lock().unwrap();
        assert!(m.max_inflight as u64 <= fw_ble::WINDOW, "{} bytes waited at the module", m.max_inflight);
        drop(m);

        r.sim.lock().unwrap().unplugged = true;
        r.w.poll(Duration::from_millis(5));
        assert!(!r.state().connected && r.state().transport.is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn unplugging() {
        let mut r = rig();
        r.sim.lock().unwrap().unplugged = true;
        r.w.poll(Duration::from_millis(5));
        assert!(!r.state().connected);
        assert!(r.w.link.is_none());
    }
}
