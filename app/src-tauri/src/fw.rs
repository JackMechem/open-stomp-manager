//! Open Stomp custom firmware: find a pedal running it (USB serial on 3962:2000, the pedal's own ID; 1209:0001 up to build 69), follow its status
//! line, and drive every feature it offers over USB: live parameters, chain order, presets, settings, themes,
//! the NAM / IR slots (single and bulk import), scenes, the looper, the remote buttons and the display diagnostics.
//! Runs beside the MIDI hub: the stock firmware has no serial port, so at most one of them is connected. (From v41
//! the custom firmware also has a USB MIDI port, named "Open Stomp …": the hub's `is_stomp_port` (JME / SORAN /
//! STOMPBOX) doesn't take it for a stock pedal.)
//!
//! Protocol (open-stomp-firmware: firmware/apps/v7-ui/main.c `command()`, tools/oslink.py): text lines; the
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

use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

use crate::fw_ble;
use crate::fw_convert;
use crate::fw_data::{self, DataMeta, DataStore, Summary};
use crate::fw_fx;
use crate::fw_light;
use crate::fw_presets::{self, ImportMode, ImportPlan, Preset, PresetEntry, SlotHeader};
use crate::fw_pack;
use crate::fw_proto::{self as proto, PRESETS};

/// USB IDs of Open Stomp's serial port: build 70+ keeps the pedal's own ID (stock has no serial port on it, so a serial
/// port there is Open Stomp); builds up to 69 used pid.codes' test ID.
const IDS: [(u16, u16); 2] = [(0x3962, 0x2000), (0x1209, 0x0001)];
/// How often the settings are read again (they can change on the pedal's own Settings page). Over Bluetooth less
/// often: the reply is ~2 KB, over a second of what the module delivers (~1.5 KB/s), with the worker waiting.
const SETTINGS_EVERY: Duration = Duration::from_secs(5);
const SETTINGS_EVERY_BLE: Duration = Duration::from_secs(30);
/// How many times a read that got no answer is asked again before giving up (the module list).
const READ_TRIES: usize = 3;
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
    /// The `version` reply (build 63 on): "0.9.0 build 64 model=1"; None from older firmware.
    pub version: Option<String>,
    /// Why the screen view can't show the pedal's screen (Bluetooth, firmware before build 64, no framebuffer).
    pub screen_note: Option<String>,
    /// The pedal's Settings › USB › Screen sharing is off (build 65 on, its default): the view offers to turn it on.
    pub screen_disabled: bool,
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
    /// Pedal data (fw_data.rs): a restore has written to the pedal; it must be switched off and on before anything
    /// else (until then it no longer saves its settings). Cleared when the pedal goes away.
    pub restart_needed: bool,
    /// The file name of the last data backup made this session.
    pub last_data_backup: Option<String>,
    /// A pedal's USB serial port was found but opening it was refused (Linux: the udev rules are missing).
    pub usb_denied: bool,
    /// The port was found but another program has it open (most likely another Manager window, issue #52): the hub
    /// then sees the pedal over MIDI only, as a stock pedal, so the app says why instead.
    pub usb_busy: bool,
    /// Build 73: per NAM slot (as `nam_slots`), whether the model there has a fitted filter (the Amp's "Light" data,
    /// fw_light.rs) made for it; None
    /// for an empty slot or one that couldn't be read. Empty while unknown: an older build, or over Bluetooth.
    pub nam_light: Vec<Option<bool>>,
    /// How long making the last Light data took here (seconds), once one was made this session.
    pub light_secs: Option<u32>,
    /// Build 77: the effect modules on the pedal (`fxlist`, `fxinfo`), factory, installed and hidden ones; None: not
    /// read yet, or firmware without modules (its blocks' types are the fixed lists).
    pub modules: Option<Vec<fw_fx::Module>>,
    /// The module store's room (`fxlist`).
    pub fx_store: Option<fw_fx::Store>,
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
    /// Install firmware (build 66 on): the CRC-32 of flash regions (name, offset from 0x60000000, length), to tell
    /// which backup is this pedal's. Not from the frontend.
    #[serde(skip)]
    FlashCrc { regions: Vec<(String, u32, u32)>, reply: mpsc::Sender<Result<Vec<(String, u32)>, String>> },
    /// Read the pedal's data areas (build 66, USB) into a new data backup in the Data folder (fw_data.rs).
    DataBackup,
    /// Put a data backup back (build 67, USB): only the 16 KB blocks that differ. `allow_other`: the user confirmed
    /// that it may go on a pedal other than the one it was read from.
    DataRestore {
        path: String,
        #[serde(default, rename = "allowOther")]
        allow_other: bool,
    },
    /// Export a preset (0-based) with its NAM model and IR to `path` (.ospreset, fw_presets.rs; build 66, USB).
    PresetExport { preset: u8, path: String },
    /// Export every used preset with the models they use (.ospresets).
    PresetExportAll { path: String },
    /// Import an export (build 67, USB) as planned again now; `confirm`: the user agreed to the presets it replaces.
    PresetImport { path: String, mode: ImportMode, confirm: bool },
    /// What importing `path` would do on this pedal (`Fw::preset_plan`).
    #[serde(skip)]
    PresetPlan { path: String, mode: ImportMode, reply: mpsc::Sender<Result<ImportPlan, String>> },
    /// Build 73, USB: make the Light data of the model in NAM slot `slot` here (fw_light.rs) and write it beside it.
    MakeLight { slot: u8 },
    /// The same for every used NAM slot without Light data, one after another.
    MakeLightAll,
    /// Build 77: install an effect module (.osfx) from `path` (`fxput`), replacing one with the same id.
    FxInstall { path: String },
    /// Delete an installed module, or hide a factory one (`fxdel <num>`).
    FxDelete { num: u32 },
    /// Show a hidden factory module again (`fxrestore <num>`, firmware build 79 on), or every one (no number).
    FxRestore {
        #[serde(default)]
        num: Option<u32>,
    },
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
/// port. With `true`, over USB only (connected over Bluetooth already: has the cable been plugged in?).
type Opener = Box<dyn FnMut(bool) -> Option<(String, Io<Box<dyn Port>>)> + Send>;

/// How often a pedal connected over Bluetooth is looked for over USB (issue #65).
const USB_CHECK_EVERY: Duration = Duration::from_secs(1);

enum Event {
    State(Box<FwState>),
    Status(FwStatus),
    /// The mirrored screen changed (its new number): the frontend fetches it with `fw_screen`.
    Screen(u64),
}

/// Screen mirroring (firmware build 64: `fbsum`, `fb`): the pedal's framebuffer, RGB565 little-endian, 320 x 240.
pub const SCREEN_W: usize = 320;
pub const SCREEN_H: usize = 240;
const SCREEN_BAND: usize = 8;
const SCREEN_BANDS: usize = SCREEN_H / SCREEN_BAND;
const SCREEN_BAND_BYTES: usize = SCREEN_W * SCREEN_BAND * 2;
/// How often the band checksums are asked for while the screen view is open.
const SCREEN_EVERY: Duration = Duration::from_millis(70);

pub struct Screen {
    pub frame: Vec<u8>,
    pub seq: u64,
}

/// The mirrored screen as a PNG (8-bit RGB, deflate's stored blocks: no compression library needed; ~230 KB).
pub fn screen_png(rgb565: &[u8]) -> Vec<u8> {
    let mut raw = Vec::with_capacity(SCREEN_H * (1 + SCREEN_W * 3));
    for row in rgb565.as_chunks::<{ SCREEN_W * 2 }>().0.iter().take(SCREEN_H) {
        raw.push(0);
        for px in row.as_chunks::<2>().0 {
            let p = u16::from_le_bytes(*px);
            let (r, g, b) = ((p >> 11) as u8, (p >> 5 & 63) as u8, (p & 31) as u8);
            raw.extend_from_slice(&[r << 3 | r >> 2, g << 2 | g >> 4, b << 3 | b >> 2]);
        }
    }
    let mut z = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = raw.chunks(65535).collect();
    for (i, blk) in blocks.iter().enumerate() {
        z.push(u8::from(i + 1 == blocks.len()));
        let n = blk.len() as u16;
        z.extend_from_slice(&n.to_le_bytes());
        z.extend_from_slice(&(!n).to_le_bytes());
        z.extend_from_slice(blk);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &raw {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    z.extend_from_slice(&(b << 16 | a).to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |kind: &[u8], data: &[u8]| {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut body = kind.to_vec();
        body.extend_from_slice(data);
        out.extend_from_slice(&body);
        out.extend_from_slice(&fw_convert::crc32(&body).to_be_bytes());
    };
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&(SCREEN_W as u32).to_be_bytes());
    ihdr.extend_from_slice(&(SCREEN_H as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(b"IHDR", &ihdr);
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    out
}

struct Shared {
    state: Mutex<FwState>,
    status: Mutex<FwStatus>,
    cancel: AtomicBool,
    /// Where data backups go (Documents/Open Stomp/Data).
    data_dir: Mutex<Option<std::path::PathBuf>>,
    /// The screen view is open: mirror the pedal's screen.
    screen_on: AtomicBool,
    screen: Mutex<Screen>,
}

impl Shared {
    fn new() -> Arc<Shared> {
        Arc::new(Shared {
            state: Mutex::new(FwState::default()),
            status: Mutex::new(FwStatus::default()),
            cancel: AtomicBool::new(false),
            data_dir: Mutex::new(None),
            screen_on: AtomicBool::new(false),
            screen: Mutex::new(Screen { frame: vec![0; SCREEN_W * SCREEN_H * 2], seq: 0 }),
        })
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
                Event::Screen(seq) => app.emit("fw-screen", seq),
            };
        });
        // Bluetooth starts (and scans, beside the hub's own link for stock pedals) the first time no USB pedal is found
        let mut ble: Option<fw_ble::Central> = None;
        let open: Opener = Box::new(move |usb_only| {
            if let Some(path) = find_port() {
                let port = serialport::new(&path, 115_200)
                    .timeout(Duration::from_millis(20))
                    .open()
                    .map(|mut p| {
                        // the firmware only sends while DTR is up (TinyUSB tud_cdc_connected, usb_board.c): Linux
                        // raises it on open, Windows doesn't, so the pedal would hear us but never answer
                        let _ = p.write_data_terminal_ready(true);
                        let _ = p.write_request_to_send(true);
                        Box::new(p) as Box<dyn Port>
                    })
                    .map_err(|e| match e.kind {
                        // (kept apart: on Linux it means the udev rules are missing, and the Manager can add them)
                        serialport::ErrorKind::Io(k) => std::io::Error::new(k, e.description),
                        // (EBUSY: another program, most likely another Manager, has the port open: issue #52)
                        serialport::ErrorKind::NoDevice => std::io::Error::new(ErrorKind::ResourceBusy, e.description),
                        _ => std::io::Error::other(e),
                    });
                return Some((path, port));
            }
            if usb_only {
                return None;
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

    /// The screen view opened (true) or closed: mirror the pedal's screen only while it is shown.
    pub fn screen_watch(&self, on: bool) {
        self.shared.screen_on.store(on, Ordering::SeqCst);
    }

    /// The mirrored screen as it is now.
    pub fn screen(&self) -> Vec<u8> {
        self.shared.screen.lock().unwrap().frame.clone()
    }

    /// Where data backups are kept (set once at startup).
    pub fn set_data_dir(&self, dir: std::path::PathBuf) {
        *self.shared.data_dir.lock().unwrap() = Some(dir);
    }

    pub fn data_store(&self) -> Result<DataStore, String> {
        self.shared.data_dir.lock().unwrap().clone().map(|dir| DataStore { dir }).ok_or_else(|| "No folder for data backups.".into())
    }

    /// The CRC-32 of each region (name, offset, length) as the pedal computes it (`flashcrc`, build 66 on).
    pub fn flash_crcs(&self, regions: Vec<(String, u32, u32)>) -> Result<Vec<(String, u32)>, String> {
        let (tx, rx) = mpsc::channel();
        self.send(Job::FlashCrc { regions, reply: tx });
        rx.recv_timeout(Duration::from_secs(10)).map_err(|_| "No pedal with the Open Stomp firmware is connected.".to_owned())?
    }

    /// What importing a preset export would do on the pedal connected now (it reads the pedal's slot headers).
    pub fn preset_plan(&self, path: String, mode: ImportMode) -> Result<ImportPlan, String> {
        let (tx, rx) = mpsc::channel();
        self.send(Job::PresetPlan { path, mode, reply: tx });
        rx.recv_timeout(Duration::from_secs(60)).map_err(|_| "No pedal with the Open Stomp firmware is connected.".to_owned())?
    }

    /// The effect modules on the pedal and the store's room (`fxlist`), as last read.
    pub fn modules(&self) -> (Option<Vec<fw_fx::Module>>, Option<fw_fx::Store>) {
        let s = self.shared.state.lock().unwrap();
        (s.modules.clone(), s.fx_store.clone())
    }

    pub fn snapshot(&self) -> FwSnapshot {
        FwSnapshot { state: self.shared.state.lock().unwrap().clone(), status: self.shared.status.lock().unwrap().clone() }
    }
}

/// A slot's header and its whole image.
type SlotWhole = (SlotHeader, Vec<u8>);

/// The serial port of a pedal running the custom firmware, if one is plugged in. `STOMP_FIRMWARE_PORT=<path>` (debug
/// builds) uses that port instead: the firmware's `tools/pedal_pty.py` runs the firmware in an emulator behind one.
fn find_port() -> Option<String> {
    if cfg!(debug_assertions)
        && let Ok(path) = std::env::var("STOMP_FIRMWARE_PORT")
    {
        return std::path::Path::new(&path).exists().then_some(path);
    }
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
            if matches!((id("idVendor"), id("idProduct")), (Some(v), Some(p)) if IDS.contains(&(v, p))) {
                return Some(format!("/dev/{t}"));
            }
        }
        None
    }
    #[cfg(not(target_os = "linux"))]
    {
        serialport::available_ports().ok()?.into_iter().find_map(|p| match p.port_type {
            serialport::SerialPortType::UsbPort(u) if IDS.contains(&(u.vid, u.pid)) => Some(p.port_name),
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
        self.send_file("upload", image)
    }

    /// `<cmd> <len> <crc32>`, `ready`, then the bytes (`upload`, build 77 `fxput`): Ok(the text after `ok <cmd>`) or
    /// Err(the pedal's complaint).
    fn send_file(&mut self, cmd: &str, image: &[u8]) -> Io<Result<String, String>> {
        let crc = fw_convert::crc32(image);
        let lines = self.command(&format!("{cmd} {} {crc}", image.len()), Duration::from_secs(2), |l| l.starts_with("ready") || proto::is_reply_end(l))?;
        match lines.last() {
            Some(l) if l.starts_with("ready") => {}
            Some(l) => return Ok(Err(complaint(l))),
            None => return Ok(Err(format!("the pedal didn't answer “{cmd}”"))),
        }
        // (Bluetooth: whole tunnel frames)
        for chunk in image.chunks(if self.slow { 4 * fw_ble::FRAME_RAW } else { 512 }) {
            self.write(chunk)?;
        }
        // over Bluetooth the writes are paced by the pedal's credits, so at most a window (1 KB) is still in flight
        // here, a tenth of a second of the module's 115200-baud link into the pedal; the reply is one short line out.
        // Still, allow for the whole image at a quarter of that rate (100 KB: 33 s), in case credits ran ahead
        let wait = if self.slow { Duration::from_secs(8) + Duration::from_millis(image.len() as u64 / 3) } else { Duration::from_secs(8) };
        let ok = format!("ok {cmd}");
        let lines = self.read(wait, |l| l.starts_with(&ok) || l.starts_with("err"))?;
        Ok(match lines.last() {
            Some(l) if l.starts_with(&ok) => Ok(l[ok.len()..].trim().to_string()),
            Some(l) => Err(complaint(l)),
            None => Err(format!("no reply after the {}", if cmd == "upload" { "upload" } else { "file" })),
        })
    }

    /// `flashread <offset> <len>` (build 66, USB): exactly `len` bytes, or why not.
    fn flashread(&mut self, offset: u32, len: u32) -> Io<Result<Vec<u8>, String>> {
        let head = format!("flashread {offset} {len} ");
        let lines = self.command(&format!("flashread {offset} {len}"), Duration::from_secs(10), |l| l.starts_with("flashread ") || proto::is_reply_end(l))?;
        let Some(l) = lines.last() else { return Ok(Err("the pedal didn't answer".into())) };
        let Some(b) = l.strip_prefix(head.as_str()) else { return Ok(Err(complaint(l))) };
        Ok(match B64.decode(b.trim()) {
            Ok(d) if d.len() == len as usize => Ok(d),
            Ok(d) => Err(format!("{} bytes came instead of {len}", d.len())),
            Err(_) => Err("the reply was damaged".into()),
        })
    }

    /// `flashcrc <offset> <len>` (build 66): the pedal's CRC-32 of that flash, or None.
    fn flashcrc(&mut self, offset: u32, len: u32) -> Io<Option<u32>> {
        self.line(&format!("flashcrc {offset} {len}"), |t| crate::install::parse_flashcrc(t, offset, len))
    }

    /// `datawrite <offset> <len> <crc32>`, then the bytes (build 67, USB), as `upload` sends them.
    fn datawrite(&mut self, offset: u32, data: &[u8]) -> Io<Result<(), String>> {
        let crc = fw_convert::crc32(data);
        let lines = self.command(&format!("datawrite {offset} {} {crc}", data.len()), Duration::from_secs(2), |l| l.starts_with("ready") || proto::is_reply_end(l))?;
        match lines.last() {
            Some(l) if l.starts_with("ready") => {}
            Some(l) => return Ok(Err(complaint(l))),
            None => return Ok(Err("the pedal didn't answer".into())),
        }
        for chunk in data.chunks(512) {
            self.write(chunk)?;
        }
        let lines = self.read(Duration::from_secs(8), |l| l.starts_with("ok datawrite") || l.starts_with("err"))?;
        Ok(match lines.last() {
            Some(l) if l.starts_with("ok datawrite") => Ok(()),
            Some(l) => Err(complaint(l)),
            None => Err("no reply after the block".into()),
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
    /// When a pedal on Bluetooth was last looked for over USB.
    usb_checked: Instant,
    /// Screen mirroring: the band checksums last fetched (empty: fetch everything), when they were last asked for,
    /// and whether this pedal can (None: not tried yet).
    screen_sums: Vec<String>,
    screen_at: Instant,
    screen_ok: Option<bool>,
    /// Build 73: each NAM slot's name when its Light status (`nam_light`) was read; a slot whose name differs is read
    /// again. Cleared to read them all.
    light_seen: Vec<Option<String>>,
    /// How Light data is made (the tests make it quickly).
    light_opts: fw_light::Options,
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
            usb_checked: Instant::now(),
            screen_sums: Vec::new(),
            screen_at: Instant::now(),
            screen_ok: None,
            light_seen: Vec::new(),
            light_opts: fw_light::Options::default(),
        }
    }

    fn run(mut self, rx: Receiver<Job>) {
        loop {
            if self.link.is_none() {
                self.connect();
            } else if self.link.as_ref().is_some_and(|l| l.slow) && self.usb_checked.elapsed() >= USB_CHECK_EVERY {
                self.usb_checked = Instant::now();
                self.move_to_usb();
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
                        self.open = Box::new(|_| None);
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
        let found = (self.open)(false);
        self.found(found);
    }

    /// Issue #65: connected over Bluetooth and the USB cable is plugged in: move to USB, as the stock firmware's link
    /// does (open_stomp's device.rs). Opening the USB port replaces the Bluetooth link, and dropping that disconnects
    /// it. If the USB port can't be opened, Bluetooth stays and the message says why.
    fn move_to_usb(&mut self) {
        let found = (self.open)(true);
        self.found(found);
    }

    /// Connect to the pedal the opener found, or say why its port couldn't be opened.
    fn found(&mut self, found: Option<(String, Io<Box<dyn Port>>)>) {
        let Some((path, port)) = found else {
            self.failed = None;
            if self.state().usb_denied || self.state().usb_busy {
                // (unplugged meanwhile: nothing to say about its port any more)
                self.set(|s| {
                    s.usb_denied = false;
                    s.usb_busy = false;
                });
                self.emit();
            }
            return;
        };
        match port {
            Ok(p) => {
                self.failed = None;
                let transport = Transport::of(&path);
                self.link = Some(Link::new(p, transport));
                self.last_preset = None;
                self.last_theme = None;
                self.screen_sums.clear();
                self.screen_ok = None;
                self.set(|s| {
                    *s = FwState { connected: true, port: Some(path), transport: Some(transport), ..FwState::default() };
                });
                self.emit();
                self.run_job(Job::Refresh);
            }
            Err(e) => {
                let denied = e.kind() == ErrorKind::PermissionDenied;
                let busy = e.kind() == ErrorKind::ResourceBusy;
                if self.failed.as_deref() != Some(&path) || self.state().usb_denied != denied || self.state().usb_busy != busy {
                    self.set(|s| {
                        s.usb_denied = denied;
                        s.usb_busy = busy;
                    });
                    self.message(Err(if busy {
                        format!("Found the pedal at {path}, but another program has it open (another Open Stomp Manager?)")
                    } else {
                        format!("Found the pedal at {path} but couldn't open it: {e}")
                    }));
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
            return;
        }
        if self.shared.screen_on.load(Ordering::SeqCst) {
            if self.screen_ok != Some(false) && self.screen_at.elapsed() >= SCREEN_EVERY {
                self.screen_at = Instant::now();
                if self.mirror().is_err() {
                    self.lost();
                }
            }
        } else if !self.screen_sums.is_empty() {
            self.screen_sums.clear();                 // (reopened: everything again, it may have changed meanwhile)
        }
    }

    /// One round of screen mirroring: the band checksums, then the bands that changed, in runs.
    fn mirror(&mut self) -> Io<()> {
        if self.link.as_ref().is_some_and(|l| l.slow) {
            return self.screen_off("The screen can be shown over USB only.");
        }
        let lines = self.with_link(|l| l.command("fbsum", Duration::from_secs(2), |x| x.starts_with("fbsum") || proto::is_reply_end(x)))?;
        let sums: Vec<String> = match lines.last() {
            Some(l) if l == "fbsum off" => return self.screen_off("The pedal can't share its screen right now. Restart it and try again."),
            Some(l) if l == "fbsum disabled" => return self.screen_paused(),
            Some(l) if l.starts_with("fbsum ") => l.split_whitespace().skip(1).map(str::to_string).collect(),
            Some(l) if l.starts_with('?') => return self.screen_off("This version of the Open Stomp firmware can't share its screen: update it to show the screen here."),
            _ => return Ok(()),                       // (no answer this time: try again)
        };
        if sums.len() != SCREEN_BANDS {
            return self.screen_off("The pedal's screen couldn't be read. Reconnect it and try again.");
        }
        if self.screen_ok != Some(true) {
            self.screen_ok = Some(true);
            self.set(|s| {
                s.screen_note = None;
                s.screen_disabled = false;
            });
            self.emit();
        }
        let changed: Vec<usize> = (0..SCREEN_BANDS).filter(|&i| self.screen_sums.get(i) != Some(&sums[i])).collect();
        if changed.is_empty() {
            return Ok(());
        }
        let mut got: Vec<(usize, Vec<u8>)> = Vec::new();
        let mut i = 0;
        while i < changed.len() {
            let mut j = i;
            while j + 1 < changed.len() && changed[j + 1] == changed[j] + 1 {
                j += 1;
            }
            let (b0, n) = (changed[i], changed[j] - changed[i] + 1);
            let head = format!("fb {b0} {n} ");
            let lines = self.with_link(|l| l.command(&format!("fb {b0} {n}"), Duration::from_secs(3), |x| x.starts_with("fb ") || proto::is_reply_end(x)))?;
            let data = lines.last().and_then(|l| l.strip_prefix(head.as_str())).and_then(|b| B64.decode(b.trim()).ok());
            match data {
                Some(d) if d.len() == n * SCREEN_BAND_BYTES => got.push((b0, d)),
                _ => return Ok(()),                   // (a garbled reply: the checksums aren't kept, so next time again)
            }
            i = j + 1;
        }
        let seq = {
            let mut sc = self.shared.screen.lock().unwrap();
            for (b0, d) in got {
                sc.frame[b0 * SCREEN_BAND_BYTES..b0 * SCREEN_BAND_BYTES + d.len()].copy_from_slice(&d);
            }
            sc.seq += 1;
            sc.seq
        };
        self.screen_sums = sums;
        (self.sink)(Event::Screen(seq));
        Ok(())
    }

    /// Screen sharing is off on the pedal: say so, and look again about once a second (it may be turned on there).
    fn screen_paused(&mut self) -> Io<()> {
        self.screen_ok = None;
        self.screen_sums.clear();
        self.screen_at = Instant::now() + Duration::from_millis(900);
        if !self.state().screen_disabled {
            self.set(|s| {
                s.screen_disabled = true;
                s.screen_note = Some("To see the pedal's screen here, turn on Screen sharing (on the pedal: Settings › USB).".into());
            });
            self.emit();
        }
        Ok(())
    }

    fn screen_off(&mut self, why: &str) -> Io<()> {
        self.screen_ok = Some(false);
        self.set(|s| s.screen_note = Some(why.to_string()));
        self.emit();
        Ok(())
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
        self.read_light()
    }

    /// Build 73, USB: can this pedal play Light data, and can it be read and written here?
    fn light_ready(&self) -> bool {
        self.data_ready(fw_light::LIGHT_BUILD, "").is_ok()
    }

    /// Which NAM slots have Light data for their model (`nam_light`): the slots not read yet, or whose name changed.
    fn read_light(&mut self) -> Io<()> {
        if !self.light_ready() {
            self.light_seen.clear();
            self.set(|s| s.nam_light.clear());
            return Ok(());
        }
        let names = self.slots_of(Kind::Nam);
        let mut light = self.state().nam_light.clone();
        light.resize(names.len(), None);
        self.light_seen.resize(names.len(), None);
        for (i, name) in names.iter().enumerate() {
            if name.is_none() || i >= fw_presets::SLOT_COUNT {
                light[i] = None;
                self.light_seen[i] = None;
            } else if self.light_seen[i] != *name || light[i].is_none() {
                light[i] = self.light_of(i)?;
                self.light_seen[i] = light[i].and(name.clone());
            }
        }
        self.set(|s| s.nam_light = light);
        Ok(())
    }

    /// NAM slot `i`: Light data for its model? None: empty, or it couldn't be read.
    fn light_of(&mut self, i: usize) -> Io<Option<bool>> {
        let crc = match self.slot_header(Kind::Nam, i)? {
            Ok(Some(h)) => h.payload_crc,
            _ => return Ok(None),
        };
        let at = fw_presets::slot_offset(Kind::Nam, i) + fw_light::LIGHT_OFF;
        Ok(self.with_link(|l| l.flashread(at, fw_light::HEAD as u32))?.ok().map(|h| fw_light::has_light(&h, crc)))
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
            self.light_seen.clear();
            let keys = self.with_link(|l| l.line("help", proto::parse_help))?;
            self.set(|s| s.keys = keys.unwrap_or_default());
            let version = self.with_link(|l| l.ask("version", Duration::from_secs(2)))?;
            self.set(|s| s.version = version.ok().map(|v| v.trim_start_matches("ok version").trim().to_string()));
        }
        self.read_slots()?;
        self.read_presets()?;
        self.read_settings()?;
        let themes = self.with_link(|l| l.line("themes", proto::parse_themes))?;
        self.set(|s| s.themes = themes.unwrap_or_default());
        self.read_cc(true)?;
        self.read_theme_colors()?;
        if everything {
            self.read_modules()?;
        }
        Ok(())
    }

    /// Build 77: the effect modules (`fxlist`, then `fxinfo` for each). Older firmware: None (`? fxlist`).
    ///
    /// Only `? fxlist` means older firmware. A reply that doesn't come is asked for again: the first read after the
    /// pedal restarts can take longer than the wait, and taking that for "no modules" hid the Modules tab until
    /// Refresh. A list that still can't be read whole leaves the one there was.
    fn read_modules(&mut self) -> Io<()> {
        let mut store = None;
        for _ in 0..READ_TRIES {
            let lines = self.with_link(|l| {
                l.command("fxlist", Duration::from_secs(2), |x| fw_fx::parse_fxlist(x).is_some() || proto::is_reply_end(x))
            })?;
            match lines.last() {
                Some(l) if l.starts_with('?') => {
                    self.set(|s| {
                        s.modules = None;
                        s.fx_store = None;
                    });
                    return Ok(());
                }
                Some(l) => {
                    store = fw_fx::parse_fxlist(l);
                    if store.is_some() {
                        break;
                    }
                }
                None => {}
            }
        }
        let Some(store) = store else { return Ok(()) };
        let mut list = Vec::with_capacity(store.count);
        for i in 0..store.count.min(256) {
            let mut m = None;
            for _ in 0..READ_TRIES {
                m = self.with_link(|l| l.line(&format!("fxinfo {i}"), fw_fx::parse_fxinfo))?;
                if m.is_some() {
                    break;
                }
            }
            let Some(m) = m else { return Ok(()) };
            list.push(m);
        }
        self.set(|s| {
            s.modules = Some(list);
            s.fx_store = Some(store);
        });
        Ok(())
    }

    /// The module `fxdel <num>` takes: an installed one with this number, else a factory one shown.
    fn module(&self, num: u32) -> Option<fw_fx::Module> {
        let s = self.state();
        let list = s.modules.as_ref()?;
        ["installed", "factory"].iter().find_map(|w| list.iter().find(|m| m.num == num && m.place == *w)).cloned()
    }

    fn fx_install(&mut self, path: &str) -> Io<Outcome> {
        if self.state().modules.is_none() {
            return Ok(Some(Err("This pedal's firmware can't install effect modules: that needs build 77 or later.".into())));
        }
        if self.link.as_ref().is_some_and(|l| l.slow) {
            return Ok(Some(Err("Installing an effect module needs the USB cable: it isn't possible over Bluetooth.".into())));
        }
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) => return Ok(Some(Err(format!("Couldn't read {path}: {e}")))),
        };
        let file = Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string());
        let info = match fw_fx::inspect(&bytes) {
            Ok(i) => i,
            Err(e) => return Ok(Some(Err(format!("{file}: {e}.")))),
        };
        if let Some(why) = &info.blocked {
            return Ok(Some(Err(format!("{} can't be installed: {why}.", info.name))));
        }
        self.busy(format!("Installing {}", info.name));
        let r = self.with_link(|l| l.send_file("fxput", &bytes))?;
        self.read_modules()?;
        Ok(Some(match r {
            Ok(_) => Ok(format!("Installed {} (version {}). It's in the {} Type lists now.", info.name, info.version, kind_name(info.kind))),
            Err(e) => Err(format!("The pedal didn't install {}: {}", info.name, e.trim_start_matches("fxput").trim())),
        }))
    }

    fn fx_delete(&mut self, num: u32) -> Io<Outcome> {
        let m = self.module(num);
        let name = m.as_ref().map_or_else(|| format!("module {num}"), |m| m.name.clone());
        let factory = m.as_ref().is_some_and(|m| m.place == "factory");
        let r = self.with_link(|l| l.ask(&format!("fxdel {num}"), Duration::from_secs(5)))?;
        self.read_modules()?;
        Ok(Some(match r {
            Ok(_) if factory => Ok(format!("Deleted {name}. It comes with the firmware: Install on the Modules page puts it back.")),
            Ok(_) => Ok(format!("Deleted {name}.")),
            Err(e) => Err(format!("The pedal didn't delete {name}: {}", e.trim_start_matches("fxdel").trim())),
        }))
    }

    fn fx_restore(&mut self, num: Option<u32>) -> Io<Outcome> {
        let name = num.map(|n| {
            let s = self.state();
            let hidden = s.modules.as_ref().and_then(|l| l.iter().find(|m| m.num == n && m.place == "hidden").cloned());
            hidden.map_or_else(|| format!("module {n}"), |m| m.name)
        });
        let cmd = num.map_or_else(|| "fxrestore".to_string(), |n| format!("fxrestore {n}"));
        let r = self.with_link(|l| l.ask(&cmd, Duration::from_secs(5)))?;
        self.read_modules()?;
        Ok(Some(match (r, name) {
            (Ok(_), Some(name)) => Ok(format!("Installed {name} again.")),
            (Ok(_), None) => Ok("Every built-in effect is installed again.".into()),
            (Err(e), Some(name)) => Err(format!("The pedal didn't install {name} again: {}", e.trim_start_matches("fxrestore").trim())),
            (Err(e), None) => Err(format!("The pedal didn't install its built-in effects again: {e}")),
        }))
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
            if !matches!(job, Job::ClearMessage | Job::FlashCrc { .. } | Job::PresetPlan { .. }) {
                self.message(Err("The pedal isn't connected with the custom firmware.".into()));
            }
            self.emit();
            return;
        }
        // after a data restore nothing may change the pedal until it restarts (its memory still holds the old data)
        if self.state().restart_needed
            && !matches!(
                job,
                Job::ClearMessage | Job::Shutdown(_) | Job::FlashCrc { .. } | Job::DataRestore { .. } | Job::PresetExport { .. } | Job::PresetExportAll { .. }
            )
        {
            if let Job::PresetPlan { reply, .. } = job {
                let _ = reply.send(Err(fw_data::RESTART.into()));
            }
            self.message(Err(fw_data::RESTART.into()));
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
            Job::DataBackup => self.data_backup(),
            Job::DataRestore { path, allow_other } => self.data_restore(&path, allow_other),
            Job::PresetExport { preset, path } => self.preset_export(Some(preset as usize), &path),
            Job::PresetExportAll { path } => self.preset_export(None, &path),
            Job::PresetImport { path, mode, confirm } => self.preset_import(&path, mode, confirm),
            Job::PresetPlan { path, mode, reply } => self.import_plan(&path, mode).map(|r| {
                let _ = reply.send(r.map(|(_, plan)| plan));
                None
            }),
            Job::FlashCrc { regions, reply } => self.flash_crcs(&regions).map(|r| {
                let _ = reply.send(r);
                None
            }),
            Job::MakeLight { slot } => self.make_light(Some(slot as usize)),
            Job::MakeLightAll => self.make_light(None),
            Job::FxInstall { path } => self.fx_install(&path),
            Job::FxDelete { num } => self.fx_delete(num),
            Job::FxRestore { num } => self.fx_restore(num),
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

    /// The pedal can do this data job: connected over USB with firmware `build` or later.
    fn data_ready(&self, build: u32, what: &str) -> Result<(), String> {
        if self.link.as_ref().is_some_and(|l| l.slow) {
            return Err(format!("{what} needs the USB cable: it isn't possible over Bluetooth."));
        }
        let v = self.state().version.clone();
        match v.as_deref().map(fw_data::parse_version) {
            Some((Some(b), _)) if b >= build => Ok(()),
            _ => Err(format!(
                "{what} needs Open Stomp build {build} or later; this pedal runs {}. Install a newer build first.",
                v.as_deref().map_or("an older build".to_owned(), |v| v.split(" model=").next().unwrap_or(v).to_owned())
            )),
        }
    }

    fn data_progress(&mut self, text: String, done: usize, total: usize, cancellable: bool) {
        self.set(|s| {
            s.busy = Some(text);
            s.progress = Some([done, total]);
            s.cancellable = cancellable;
            s.message = None;
        });
        self.emit();
    }

    fn unit_crcs(&mut self) -> Io<Result<Vec<(String, u32)>, String>> {
        let regions: Vec<(String, u32, u32)> = crate::install::ID_REGIONS.iter().map(|(n, a, l)| (n.to_string(), *a, *l)).collect();
        self.flash_crcs(&regions)
    }

    /// Each area, 1 MB at a time: does the pedal hold `areas`?
    fn data_verify(&mut self, areas: &[Vec<u8>]) -> Io<bool> {
        for (&(off, len), d) in fw_data::AREAS.iter().zip(areas) {
            let mut at = 0;
            while at < len {
                let n = fw_data::CRC_PIECE.min(len - at);
                if self.with_link(|l| l.flashcrc(off + at, n))? != Some(fw_convert::crc32(&d[at as usize..(at + n) as usize])) {
                    return Ok(false);
                }
                at += n;
            }
        }
        Ok(true)
    }

    /// Read both data areas, check them against the pedal's own CRCs, and save a new data backup.
    fn data_backup(&mut self) -> Io<Outcome> {
        if let Err(e) = self.data_ready(fw_data::BACKUP_BUILD, "Backing up the pedal's data") {
            return Ok(Some(Err(e)));
        }
        let Some(dir) = self.shared.data_dir.lock().unwrap().clone() else { return Ok(Some(Err("No folder for data backups.".into()))) };
        self.shared.cancel.store(false, Ordering::SeqCst);
        self.busy("Backing up the pedal's data".into());
        let unit = match self.unit_crcs()? {
            Ok(u) => u,
            Err(e) => return Ok(Some(Err(e))),
        };
        self.read_slots()?;
        self.read_presets()?;
        let total: usize = fw_data::AREAS.iter().map(|a| a.1.div_ceil(fw_data::READ_CHUNK) as usize).sum();
        let mut done = 0;
        let mut areas = Vec::new();
        for &(off, len) in &fw_data::AREAS {
            let mut d = Vec::with_capacity(len as usize);
            let mut at = 0;
            while at < len {
                if self.shared.cancel.load(Ordering::SeqCst) {
                    return Ok(Some(Err("Data backup cancelled; nothing was saved.".into())));
                }
                self.data_progress(format!("Reading the pedal's data: {}%", done * 100 / total), done, total, true);
                let n = fw_data::READ_CHUNK.min(len - at);
                match self.with_link(|l| l.flashread(off + at, n))? {
                    Ok(b) => d.extend_from_slice(&b),
                    Err(e) => return Ok(Some(Err(format!("Reading the pedal's data failed at {:#x}: {e}. Nothing was saved.", off + at)))),
                }
                at += n;
                done += 1;
            }
            areas.push(d);
        }
        self.data_progress("Checking what was read".into(), total, total, false);
        if !self.data_verify(&areas)? {
            return Ok(Some(Err("What was read doesn't match what the pedal holds (the check after reading failed). Nothing was saved; try again.".into())));
        }
        let (version, summary) = {
            let s = self.state();
            (s.version.clone(), Summary::of(&s.presets, &s.nam_slots, &s.ir_slots))
        };
        let now = chrono::Local::now();
        let meta = DataMeta::new(version.as_deref(), unit, &areas, summary, now);
        Ok(Some(match (DataStore { dir }).save(&meta, &areas, now) {
            Ok(info) => {
                self.set(|s| s.last_data_backup = Some(info.file.clone()));
                Ok(format!("Saved the pedal's data to {}.", info.file))
            }
            Err(e) => Err(format!("Couldn't save the data backup: {e}")),
        }))
    }

    /// Put a data backup back: each 16 KB block whose CRC differs is written (`datawrite`), then both areas are checked.
    fn data_restore(&mut self, path: &str, allow_other: bool) -> Io<Outcome> {
        if let Err(e) = self.data_ready(fw_data::RESTORE_BUILD, "Putting data back") {
            return Ok(Some(Err(e)));
        }
        let (meta, mut areas) = match fw_data::read_file(Path::new(path)) {
            Ok(x) => x,
            Err(e) => return Ok(Some(Err(format!("That data backup can't be used: {e}")))),
        };
        fw_data::blank_crash_record(&mut areas);                 // (an old crash record is not data to put back)
        self.shared.cancel.store(false, Ordering::SeqCst);
        self.busy("Checking which pedal this is".into());
        let unit = match self.unit_crcs()? {
            Ok(u) => u,
            Err(e) => return Ok(Some(Err(e))),
        };
        let model = self.state().version.as_deref().and_then(|v| fw_data::parse_version(v).1);
        let other_model = meta.model_id.zip(model).is_some_and(|(a, b)| a != b);
        if !allow_other && (!meta.same_unit(&unit) || other_model) {
            return Ok(Some(Err("This data backup was made on another pedal. Confirm that it should go on this one to put it back.".into())));
        }
        let blocks = fw_data::blocks();
        let total = blocks.len();
        let (mut written, mut skipped) = (0, 0);
        let mut touched = false;
        let mut stop: Option<String> = None;
        for (i, &(a, off, at)) in blocks.iter().enumerate() {
            if self.shared.cancel.load(Ordering::SeqCst) {
                stop = Some("Stopped part way.".into());
                break;
            }
            self.data_progress(format!("Putting the data back: {written} blocks written, {skipped} already the same"), i, total, true);
            let data = &areas[a][at..at + fw_data::WRITE_BLOCK as usize];
            let want = fw_convert::crc32(data);
            match self.with_link(|l| l.flashcrc(off, fw_data::WRITE_BLOCK))? {
                Some(c) if c == want => {
                    skipped += 1;
                    continue;
                }
                Some(_) => {}
                None => {
                    stop = Some(format!("The pedal didn't say what it holds at {off:#x}."));
                    break;
                }
            }
            touched = true;
            let mut r = self.with_link(|l| l.datawrite(off, data))?;
            if matches!(&r, Err(e) if e.ends_with("crc")) {
                r = self.with_link(|l| l.datawrite(off, data))?;
            }
            match r {
                Ok(()) => written += 1,
                Err(e) => {
                    stop = Some(format!("The pedal refused the block at {off:#x}: {e}."));
                    break;
                }
            }
        }
        if touched {
            self.set(|s| s.restart_needed = true);
        }
        let restart = if touched { format!(" {}", fw_data::RESTART) } else { String::new() };
        if let Some(why) = stop {
            let state = if touched { " Part of the data was put back; restore again to finish." } else { " Nothing was written." };
            return Ok(Some(Err(format!("{why}{state}{restart}"))));
        }
        self.data_progress("Checking the pedal's data".into(), total, total, false);
        if !self.data_verify(&areas)? {
            return Ok(Some(Err(format!("The check after writing failed: the pedal doesn't hold the backup's data. Restore again.{restart}"))));
        }
        Ok(Some(Ok(if written == 0 {
            "The pedal already holds exactly this data; nothing was written.".into()
        } else {
            format!("Put the data back: {written} blocks written, {skipped} already the same.{restart}")
        })))
    }

    /// Preset `i` (0-based) from its sector: None when empty.
    fn preset_image(&mut self, i: usize) -> Io<Result<Option<Preset>, String>> {
        Ok(self.with_link(|l| l.flashread(fw_presets::preset_offset(i), fw_presets::SECTOR as u32))?.map(|b| Preset::parse(&b)))
    }

    /// Slot `i`'s header: None when empty.
    fn slot_header(&mut self, kind: Kind, i: usize) -> Io<Result<Option<SlotHeader>, String>> {
        let r = self.with_link(|l| l.flashread(fw_presets::slot_offset(kind, i), fw_presets::SLOT_HDR as u32))?;
        Ok(r.map(|h| fw_presets::parse_header(kind, &h)))
    }

    /// Slot `i`'s whole image (header + payload), checked: Ok(None) when empty, Err(why) when it can't be read or used.
    fn slot_whole(&mut self, kind: Kind, i: usize) -> Io<Result<Option<SlotWhole>, String>> {
        let h = match self.slot_header(kind, i)? {
            Ok(Some(h)) => h,
            Ok(None) => return Ok(Ok(None)),
            Err(e) => return Ok(Err(e)),
        };
        let len = (fw_presets::SLOT_HDR + h.payload_len as usize) as u32;
        Ok(match self.with_link(|l| l.flashread(fw_presets::slot_offset(kind, i), len))? {
            Ok(img) => fw_presets::check_image(kind, &img).map(|h| Some((h, img))),
            Err(e) => Err(e),
        })
    }

    /// The headers of the used slots of a kind (the `slots` list says which are used); None: empty.
    fn slot_headers(&mut self, kind: Kind) -> Io<Result<Vec<Option<SlotHeader>>, String>> {
        let list = self.slots_of(kind);
        let mut out = Vec::with_capacity(list.len());
        for (i, used) in list.iter().enumerate() {
            if used.is_none() || i >= fw_presets::SLOT_COUNT {
                out.push(None);
                continue;
            }
            match self.slot_header(kind, i)? {
                Ok(h) => out.push(h),
                Err(e) => return Ok(Err(e)),
            }
        }
        Ok(Ok(out))
    }

    /// Export preset `which` (0-based), or every used one, with the NAM models and IRs they use.
    fn preset_export(&mut self, which: Option<usize>, path: &str) -> Io<Outcome> {
        if let Err(e) = self.data_ready(fw_presets::EXPORT_BUILD, "Exporting presets") {
            return Ok(Some(Err(e)));
        }
        self.busy("Exporting presets".into());
        self.read_presets()?;
        let numbers: Vec<usize> = match which {
            Some(i) => vec![i],
            None => self.state().presets.iter().enumerate().filter(|(_, n)| n.is_some()).map(|(i, _)| i).collect(),
        };
        if numbers.is_empty() {
            return Ok(Some(Err("The pedal has no presets to export.".into())));
        }
        let single = which.is_some();
        let mut entries = Vec::new();
        let mut images: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        // a slot read once: (kind, slot) -> its file name and header, or why it isn't included
        let mut seen: BTreeMap<(u32, usize), Result<(String, SlotHeader), String>> = BTreeMap::new();
        let total = numbers.len();
        for (n, &i) in numbers.iter().enumerate() {
            self.data_progress(format!("Exporting preset {} of {total}", n + 1), n, total, false);
            let p = match self.preset_image(i)? {
                Ok(Some(p)) => p,
                Ok(None) if single => return Ok(Some(Err(format!("Preset {} is empty.", i + 1)))),
                Ok(None) => continue,
                Err(e) => return Ok(Some(Err(format!("Reading preset {} failed: {e}", i + 1)))),
            };
            if let Some((k, _)) = p.values.iter().find(|(_, v)| !v.is_finite()) {
                return Ok(Some(Err(format!("Preset {} “{}” has a value {k} that isn't a number; it can't be exported.", i + 1, p.name))));
            }
            let mut notes = Vec::new();
            let mut refs = [None, None];
            for (r, kind, key) in [(0, Kind::Nam, fw_presets::NAM_KEY), (1, Kind::Ir, fw_presets::IR_KEY)] {
                let what = kind.what();
                let slot = match p.slot_ref(key) {
                    Some(fw_presets::M_USB) => {
                        notes.push(format!("Its {what} is the last USB upload; not included."));
                        continue;
                    }
                    Some(s) if (s as usize) < fw_presets::SLOT_COUNT => s as usize,
                    _ => {
                        notes.push(format!("Its {what} number isn't a slot; not included."));
                        continue;
                    }
                };
                let got = match seen.get(&(fw_presets::kind_code(kind), slot)) {
                    Some(g) => g.clone(),
                    None => {
                        let g = match self.slot_whole(kind, slot)? {
                            Ok(Some((h, img))) => {
                                let file = fw_presets::slot_file(kind, h.payload_crc, single);
                                images.insert(file.clone(), img);
                                Ok((file, h))
                            }
                            Ok(None) => Err(format!("Its {what} slot {} is empty; not included.", slot + 1)),
                            Err(e) => Err(format!("Its {what} in slot {} can't be used ({e}); not included.", slot + 1)),
                        };
                        seen.insert((fw_presets::kind_code(kind), slot), g.clone());
                        g
                    }
                };
                match got {
                    Ok((_, h)) => refs[r] = Some(fw_presets::slot_ref(kind, &h, slot, single)),
                    Err(note) => notes.push(note),
                }
            }
            let [nam, ir] = refs;
            entries.push(PresetEntry { number: Some(i + 1), name: p.name, values: p.values, nam, ir, notes });
        }
        let version = self.state().version.clone();
        if let Err(e) = fw_presets::write_file(Path::new(path), single, &entries, &images, version.as_deref(), chrono::Local::now()) {
            return Ok(Some(Err(format!("Couldn't save the export: {e}"))));
        }
        let file = Path::new(path).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
        Ok(Some(Ok(if single {
            let e = &entries[0];
            let notes = if e.notes.is_empty() { String::new() } else { format!(" {}", e.notes.join(" ")) };
            format!("Exported “{}” to {file}.{notes}", e.name)
        } else {
            let left_out = entries.iter().filter(|e| !e.notes.is_empty()).count();
            let notes = if left_out == 0 { String::new() } else { format!(" {left_out} of them without a model or IR (the last USB upload, or an empty slot).") };
            format!("Exported {} presets and {} models and IRs to {file}.{notes}", entries.len(), images.len())
        })))
    }

    /// Read and check an export, then plan it against the pedal as it is now.
    fn import_plan(&mut self, path: &str, mode: ImportMode) -> Io<Result<(fw_presets::Pack, ImportPlan), String>> {
        if let Err(e) = self.data_ready(fw_presets::IMPORT_BUILD, "Importing presets") {
            return Ok(Err(e));
        }
        let pack = match fw_presets::read_file(Path::new(path)) {
            Ok(p) => p,
            Err(e) => return Ok(Err(format!("That file can't be imported: {e}"))),
        };
        self.read_presets()?;
        self.read_slots()?;
        let needs = |k: Kind| pack.slots.values().any(|(h, _)| h.kind == k);
        let mut heads = [Vec::new(), Vec::new()];
        for (n, kind) in [(0, Kind::Nam), (1, Kind::Ir)] {
            if needs(kind) {
                match self.slot_headers(kind)? {
                    Ok(h) => heads[n] = h,
                    Err(e) => return Ok(Err(format!("Reading the pedal's slots failed: {e}"))),
                }
            }
        }
        let presets = self.state().presets.clone();
        if presets.len() != fw_presets::PRESET_COUNT {
            return Ok(Err("The pedal's presets couldn't be read.".into()));
        }
        let file = Path::new(path).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
        let plan = fw_presets::plan(&pack, &file, &presets, &heads[0], &heads[1], mode);
        Ok(Ok((pack, plan)))
    }

    /// Import: plan again, refuse on any problem (nothing written), then the new models (`upload` + `save`), then
    /// each preset's sector (`datawrite`), then read the lists again.
    fn preset_import(&mut self, path: &str, mode: ImportMode, confirm: bool) -> Io<Outcome> {
        self.busy("Checking the import".into());
        let (pack, plan) = match self.import_plan(path, mode)? {
            Ok(x) => x,
            Err(e) => return Ok(Some(Err(e))),
        };
        if let Some(p) = &plan.problem {
            return Ok(Some(Err(format!("{p} Nothing was imported."))));
        }
        if plan.replaces() > 0 && !confirm {
            return Ok(Some(Err("This import replaces presets on the pedal; confirm that first. Nothing was imported.".into())));
        }
        let new: Vec<&fw_presets::PlanSlot> = plan.slots.iter().filter(|s| !s.reuse).collect();
        let total = new.len() + plan.presets.len();
        let mut done = 0;
        for s in &new {
            self.data_progress(format!("Importing: saving {} “{}” to slot {}", s.kind.what(), s.name, s.slot), done, total, false);
            let c = fw_convert::Converted { image: pack.slots[&s.file].1.clone(), name: s.name.clone(), description: String::new(), skip: 0 };
            if let Err(e) = self.put(s.kind, &c, Some((s.slot - 1) as u8))? {
                self.read_slots()?;
                return Ok(Some(Err(format!("Importing stopped: {e}. No preset was written."))));
            }
            done += 1;
        }
        let mut written = Vec::new();
        for (i, pp) in plan.presets.iter().enumerate() {
            self.data_progress(format!("Importing: preset {} “{}”", pp.to, pp.name), done, total, false);
            let sector = match fw_presets::preset_for(&pack, &plan, i).and_then(|p| p.sector()) {
                Ok(s) => s,
                Err(e) => return Ok(Some(Err(format!("Importing stopped at “{}”: {e}", pp.name)))),
            };
            let off = fw_presets::preset_offset(pp.to - 1);
            let mut r = self.with_link(|l| l.datawrite(off, &sector))?;
            if matches!(&r, Err(e) if e.ends_with("crc")) {
                r = self.with_link(|l| l.datawrite(off, &sector))?;
            }
            if let Err(e) = r {
                self.read_presets()?;
                let before = if written.is_empty() { String::new() } else { format!(" Imported before it: {}.", written.join(", ")) };
                return Ok(Some(Err(format!("The pedal refused preset {} “{}”: {e}.{before}", pp.to, pp.name))));
            }
            written.push(format!("{} “{}”", pp.to, pp.name));
            done += 1;
        }
        self.read_slots()?;
        self.read_presets()?;
        let reused = plan.slots.len() - new.len();
        Ok(Some(Ok(format!(
            "Imported {} into {}. {} new models and IRs saved, {reused} already on the pedal.",
            if plan.presets.len() == 1 { format!("“{}”", plan.presets[0].name) } else { format!("{} presets", plan.presets.len()) },
            if plan.presets.len() == 1 { format!("preset {}", plan.presets[0].to) } else { "the pedal".into() },
            new.len()
        ))))
    }

    /// `flashcrc <offset> <length>` for each region; Err when the firmware doesn't know it (before build 66).
    fn flash_crcs(&mut self, regions: &[(String, u32, u32)]) -> Io<Result<Vec<(String, u32)>, String>> {
        let mut out = Vec::new();
        for (name, off, len) in regions {
            let (off, len) = (*off, *len);
            let cmd = format!("flashcrc {off} {len}");
            match self.with_link(|l| l.line(&cmd, |t| crate::install::parse_flashcrc(t, off, len)))? {
                Some(crc) => out.push((name.clone(), crc)),
                None => return Ok(Err("This pedal's firmware can't say which backup is its own (that needs build 66 or later).".into())),
            }
        }
        Ok(Ok(out))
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
            for b in proto::CHAIN_COPIES.iter().chain(proto::CHAIN_NAMES.iter()).chain([&proto::CHAIN_WAH, &proto::CHAIN_SPLIT]) {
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
        // A turn always carries its count: firmware up to 1.1.1 read `ui cw` without one as a turn of 0 (issue #56).
        let cmd = match action {
            "cw" | "ccw" => format!("ui {action} {}", count.unwrap_or(1).clamp(1, 20)),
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
        if kind == Kind::Nam && let Some(seen) = self.light_seen.get_mut(n as usize) {
            *seen = None;                         // (another model, maybe of the same name: read its Light status again)
        }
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

impl Worker {
    /// Build 73, USB: make the Light data of NAM slot `which` (0-based), or of every used slot without it, here
    /// (fw_light.rs), and write each beside its model (the slot's last 4 KB); the pedal reloads the model and takes it.
    fn make_light(&mut self, which: Option<usize>) -> Io<Outcome> {
        if let Err(e) = self.data_ready(fw_light::LIGHT_BUILD, "Making fitted filters") {
            return Ok(Some(Err(e)));
        }
        self.shared.cancel.store(false, Ordering::SeqCst);
        self.busy("Reading the slots".into());
        self.read_slots()?;
        let (names, light) = {
            let s = self.state();
            (s.nam_slots.clone(), s.nam_light.clone())
        };
        let todo: Vec<usize> = match which {
            Some(i) if names.get(i).is_some_and(Option::is_some) => vec![i],
            Some(i) => return Ok(Some(Err(format!("NAM slot {} is empty.", i + 1)))),
            None => (0..names.len()).filter(|&i| names[i].is_some() && light.get(i) == Some(&Some(false))).collect(),
        };
        if todo.is_empty() {
            return Ok(Some(Ok("Every saved model already has a fitted filter.".into())));
        }
        let total = todo.len();
        let (mut made, mut problems) = (Vec::new(), Vec::new());
        let mut stopped = false;
        for (k, &i) in todo.iter().enumerate() {
            if self.shared.cancel.load(Ordering::SeqCst) {
                stopped = true;
                break;
            }
            let name = names[i].clone().unwrap_or_default();
            match self.light_one(i, &name, k, total)? {
                Ok((null, secs)) => made.push((i, name, null, secs)),
                Err(Some(e)) => problems.push(format!("“{name}” (slot {}): {e}", i + 1)),
                Err(None) => {
                    stopped = true;
                    break;
                }
            }
        }
        if let Some(&(.., secs)) = made.last() {
            self.set(|s| s.light_secs = Some(secs.round() as u32));
        }
        if total == 1 {
            return Ok(Some(match (made.pop(), problems.pop()) {
                (Some((i, name, null, secs)), _) => Ok(format!(
                    "Saved a fitted filter for “{name}” in slot {} (made in {secs:.0} s). Its difference from the model on the test signal: {null:.1} dB (lower is closer).",
                    i + 1
                )),
                (None, Some(e)) => Err(format!("Couldn't make a fitted filter for {e}")),
                (None, None) => Err("Stopped: no fitted filter was made.".into()),
            }));
        }
        let mut text = format!("Made fitted filters for {} of {total} models", made.len());
        if !problems.is_empty() {
            text += &format!(", {} failed ({}{})", problems.len(), problems[0], if problems.len() > 1 { ", …" } else { "" });
        }
        text += if stopped { ". Stopped." } else { "." };
        Ok(Some(if made.is_empty() && !problems.is_empty() { Err(text) } else { Ok(text) }))
    }

    /// One slot's Light data, the `k`th of `total`: Ok((its null in dB, seconds)), Err(Some(why)) or Err(None) when
    /// stopped. The fit runs on its own thread while the link is kept up (status lines, the reads that are due).
    fn light_one(&mut self, i: usize, name: &str, k: usize, total: usize) -> Io<Result<(f64, f64), Option<String>>> {
        let show = |w: &mut Worker, what: &str, frac: f64| {
            let at = ((k as f64 + frac) / total as f64 * 1000.0).round() as usize;
            let text = if total == 1 {
                format!("{what} “{name}”: {}%", (frac * 100.0).round())
            } else {
                format!("{what} “{name}” ({} of {total})", k + 1)
            };
            w.data_progress(text, at, 1000, true);
        };
        show(self, "Reading", 0.0);
        let (h, img) = match self.slot_whole(Kind::Nam, i)? {
            Ok(Some(x)) => x,
            Ok(None) => return Ok(Err(Some("the slot is empty".into()))),
            Err(e) => return Ok(Err(Some(format!("reading the model failed: {e}")))),
        };
        if fw_presets::SLOT_HDR + h.payload_len as usize > fw_light::LIGHT_OFF as usize {
            return Ok(Err(Some("the model is too large to leave room for a fitted filter in its slot".into())));
        }
        let payload = img[fw_presets::SLOT_HDR..].to_vec();
        let (tx, rx) = mpsc::channel();
        let (shared, opts) = (self.shared.clone(), self.light_opts.clone());
        let started = Instant::now();
        let job = std::thread::Builder::new()
            .name("light-fit".into())
            .spawn(move || fw_light::make(&payload, &opts, &mut |st| {
                let _ = tx.send(st);
            }, &shared.cancel));
        let job = match job {
            Ok(j) => j,
            Err(e) => return Ok(Err(Some(format!("couldn't start: {e}")))),
        };
        let mut shown: Option<Instant> = None;
        let mut frac = 0.0;
        while !job.is_finished() {
            self.poll(Duration::from_millis(40));
            if self.link.is_none() {
                self.shared.cancel.store(true, Ordering::SeqCst);
                let _ = job.join();
                return Err(std::io::Error::new(ErrorKind::BrokenPipe, "pedal disconnected"));
            }
            while let Ok(st) = rx.try_recv() {
                frac = match st {
                    fw_light::Stage::Native => 0.02,
                    fw_light::Stage::Fit { step, steps } => 0.02 + 0.95 * step as f64 / steps.max(1) as f64,
                    fw_light::Stage::Finish => 0.97,
                };
            }
            if shown.is_none_or(|t| t.elapsed() >= Duration::from_millis(250)) {
                show(self, "Making the fitted filter for", frac);
                shown = Some(Instant::now());
            }
        }
        let made = match job.join() {
            Ok(Ok(Some(m))) => m,
            Ok(Ok(None)) => return Ok(Err(None)),
            Ok(Err(e)) => return Ok(Err(Some(e))),
            Err(_) => return Ok(Err(Some("the fit failed".into()))),
        };
        let secs = started.elapsed().as_secs_f64();
        show(self, "Writing the fitted filter for", 0.99);
        let mut data = made.blob;
        data.resize(fw_light::LIGHT_MAX, 0xFF);
        let at = fw_presets::slot_offset(Kind::Nam, i) + fw_light::LIGHT_OFF;
        let mut r = self.with_link(|l| l.datawrite(at, &data))?;
        if matches!(&r, Err(e) if e.ends_with("crc")) {
            r = self.with_link(|l| l.datawrite(at, &data))?;
        }
        if let Err(e) = r {
            return Ok(Err(Some(format!("the pedal refused it: {e}"))));
        }
        let now = self.light_of(i)?;
        self.set(|s| {
            if let Some(x) = s.nam_light.get_mut(i) {
                *x = now;
            }
        });
        if let Some(seen) = self.light_seen.get_mut(i) {
            *seen = now.and(Some(name.to_string()));
        }
        Ok(if now == Some(true) { Ok((made.null_db, secs)) } else { Err(Some("it was written, but the slot doesn't show it when read back".into())) })
    }
}

/// A block kind's name (fw_fx::K_*), as the pedal names the block.
fn kind_name(kind: u8) -> &'static str {
    match kind {
        fw_fx::K_OD => "OD/FX",
        fw_fx::K_MOD => "Mod",
        fw_fx::K_DLY => "Delay",
        fw_fx::K_REV => "Reverb",
        _ => "",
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
        /// The screen (build 64: `fbsum`, `fb`); None: an older build.
        fb: Option<Vec<u8>>,
        /// Settings › USB › Screen sharing is off (build 65).
        fb_disabled: bool,
        /// The flash (build 66: `flashcrc`); None: an older build.
        flash: Option<Vec<u8>>,
        /// The `version` reply's text after "ok version"; None: unknown command (before build 63).
        version: Option<String>,
        /// A `datawrite` being received: its offset (the bytes go through `upload`).
        dw: Option<u32>,
        /// The offsets of the datawrite blocks taken, in order.
        written: Vec<u32>,
        /// This many `datawrite` blocks arrive damaged ("err datawrite crc").
        garble: usize,
        /// `flashread` sends one byte short.
        short_read: bool,
        /// After this many `flashread`s and `datawrite`s, press Cancel (the worker's flag).
        cancel_at: Option<(usize, Arc<Shared>)>,
        /// The last image uploaded (`save` writes it into the flash's slot, when there is a flash).
        last_image: Vec<u8>,
        /// `presets` lists what the flash's preset sectors hold.
        flash_presets: bool,
        /// Build 77: the effect modules (`fxlist`, `fxinfo`, `fxput`, `fxdel`, `fxrestore`); None: an older build.
        fx: Option<Vec<SimFx>>,
        /// The upload being received is an `fxput`.
        fxput: bool,
        /// Commands that go unanswered, and how many more times (a pedal busy after a restart).
        deaf: BTreeMap<String, usize>,
    }

    /// A module on the simulated pedal.
    #[derive(Clone)]
    struct SimFx {
        /// The id's number (`fxdel` takes it), and the type value a preset stores.
        num: u32,
        val: u32,
        kind: u8,
        place: &'static str,
        ver: u16,
        id: String,
        name: String,
        /// `knobs=<n> k0=...`, as `fxinfo` ends.
        knobs: String,
    }

    impl SimFx {
        fn factory(val: u32, kind: u8, id: &str, name: &str) -> SimFx {
            let num = fw_fx::number(id);
            SimFx { num, val, kind, place: "factory", ver: 1, id: id.into(), name: name.into(), knobs: "knobs=1 k0=1,0.000,1.000,0.500,0,0,".into() }
        }
    }

    /// Modules as a build 77 pedal lists them: some factory ones and an installed one.
    fn sim_modules() -> Vec<SimFx> {
        vec![
            SimFx::factory(0, 1, "os.drive", "Drive"),
            SimFx::factory(1, 1, "os.red-comp", "Red Comp"),
            SimFx::factory(0, 5, "os.chorus", "Chorus"),
            SimFx::factory(0, 6, "os.digital-delay", "Digital Delay"),
            SimFx::factory(0, 7, "os.room", "Room"),
            SimFx {
                num: fw_fx::number("jane.tremolo"),
                val: fw_fx::number("jane.tremolo"),
                kind: 5,
                place: "installed",
                ver: 2,
                id: "jane.tremolo".into(),
                name: "Jane's Tremolo".into(),
                knobs: "knobs=2 k0=Rate,0.5,15,5,3,1, k1=Shape,0,1,0,8,0,Sine;Square".into(),
            },
        ]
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

        /// `cancel_at`: one more read or write; the last one presses Cancel.
        fn count_down(&mut self) {
            if let Some(c) = self.cancel_at.as_mut() {
                c.0 -= 1;
                if c.0 == 0 {
                    self.cancel_at.take().unwrap().1.cancel.store(true, Ordering::SeqCst);
                }
            }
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
            if let Some(n) = self.deaf.get_mut(c).filter(|n| **n > 0) {
                *n -= 1;
                return;
            }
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
                "presets" if self.flash_presets => {
                    let f = self.flash.as_ref().unwrap();
                    let list = (0..PRESETS)
                        .map(|i| {
                            let o = fw_presets::preset_offset(i) as usize;
                            Preset::parse(&f[o..o + 4096]).map(|p| p.name)
                        })
                        .collect();
                    self.numbered(list, "ok presets")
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
                    if let Some(f) = self.flash.as_mut() {
                        let o = fw_presets::slot_offset(if kind == 2 { Kind::Ir } else { Kind::Nam }, n - 1) as usize;
                        f[o..o + self.last_image.len()].copy_from_slice(&self.last_image);
                    }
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
                "fbsum" if self.fb.is_some() && self.fb_disabled => self.say("fbsum disabled"),
                "fbsum" if self.fb.is_some() => {
                    let f = self.fb.as_ref().unwrap();
                    let sums: Vec<String> = f.chunks(SCREEN_BAND_BYTES).map(|b| format!("{:08x}", fw_convert::crc32(b))).collect();
                    let l = format!("fbsum {}", sums.join(" "));
                    self.say(&l)
                }
                "fb" if self.fb.is_some() => {
                    let w: Vec<usize> = rest.split(' ').filter_map(|x| x.parse().ok()).collect();
                    let (b0, n) = (w[0], w[1]);
                    let d = B64.encode(&self.fb.as_ref().unwrap()[b0 * SCREEN_BAND_BYTES..(b0 + n) * SCREEN_BAND_BYTES]);
                    self.say(&format!("fb {b0} {n} {d}"))
                }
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
                "version" if self.version.is_some() => {
                    let v = self.version.clone().unwrap();
                    self.say(&format!("ok version {v}"))
                }
                "flashread" if self.flash.is_some() => {
                    self.count_down();
                    let w: Vec<usize> = rest.split(' ').filter_map(|x| x.parse().ok()).collect();
                    let mut d = self.flash.as_ref().unwrap()[w[0]..w[0] + w[1]].to_vec();
                    if self.short_read {
                        d.pop();
                    }
                    // the head, then 2048-character pieces with no line end between them, then the line end
                    self.out.extend(format!("flashread {} {} ", w[0], w[1]).as_bytes());
                    for p in d.chunks(1536) {
                        self.out.extend(B64.encode(p).as_bytes());
                    }
                    self.out.extend(b"\r\n");
                }
                "datawrite" if self.flash.is_some() => {
                    let w: Vec<u64> = rest.split(' ').filter_map(|x| x.parse().ok()).collect();
                    let (a, len, crc) = (w[0] as u32, w[1] as usize, w[2] as u32);
                    let inside = fw_data::AREAS.iter().any(|&(o, l)| a >= o && a as u64 + len as u64 <= (o + l) as u64);
                    if a % 4096 != 0 || len % 4096 != 0 || len == 0 || len > 0x4000 || !inside {
                        return self.say("err datawrite range");
                    }
                    self.count_down();
                    self.dw = Some(a);
                    self.upload = Some((len, crc, Vec::new()));
                    self.say("ready");
                }
                "flashcrc" if self.flash.is_some() => {
                    let w: Vec<usize> = rest.split(' ').filter_map(|x| x.parse().ok()).collect();
                    let crc = fw_convert::crc32(&self.flash.as_ref().unwrap()[w[0]..w[0] + w[1]]);
                    self.say(&format!("flashcrc {} {} {crc:08x}", w[0], w[1]))
                }
                "fxlist" if self.fx.is_some() => {
                    let fx = self.fx.as_ref().unwrap();
                    let used = fx.iter().filter(|m| m.place == "installed").count();
                    let l = format!("fxlist n={} store={used}/63 max=32704 format=2 abi=2", fx.len());
                    self.say(&l)
                }
                "fxinfo" if self.fx.is_some() => {
                    let Some(m) = num(rest).and_then(|i| self.fx.as_ref().unwrap().get(i).cloned()) else { return self.say("err fxinfo index") };
                    let enc = |t: &str| t.bytes().map(|b| if b.is_ascii_alphanumeric() || b".-_".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>();
                    let l = format!(
                        "fxinfo i={} num={} val={} kind={} flags=0 ver={} where={} size=4096 cost=2700 id={} name={} author=Open%20Stomp {}",
                        num(rest).unwrap(),
                        m.num,
                        m.val,
                        m.kind,
                        m.ver,
                        m.place,
                        enc(&m.id),
                        enc(&m.name),
                        m.knobs
                    );
                    self.say(&l)
                }
                "fxput" if self.fx.is_some() => {
                    let mut p = rest.split(' ');
                    let len: usize = p.next().unwrap().parse().unwrap();
                    let crc: u32 = p.next().unwrap().parse().unwrap();
                    self.upload = Some((len, crc, Vec::new()));
                    self.fxput = true;
                    self.say("ready");
                }
                "fxdel" if self.fx.is_some() => {
                    let n: u32 = rest.parse().unwrap_or(u32::MAX);
                    let fx = self.fx.as_mut().unwrap();
                    match fx.iter().position(|m| m.num == n && m.place != "hidden") {
                        Some(i) if fx[i].place == "installed" => {
                            fx.remove(i);
                        }
                        Some(i) => fx[i].place = "hidden",
                        None => return self.say("err fxdel no such module"),
                    }
                    self.say("ok fxdel")
                }
                "fxrestore" if self.fx.is_some() => {
                    let one: Option<u32> = rest.trim().parse().ok();
                    let fx = self.fx.as_mut().unwrap();
                    if let Some(n) = one {
                        match fx.iter_mut().find(|m| m.num == n && m.place == "hidden") {
                            Some(m) => m.place = "factory",
                            None => return self.say("err fxrestore no such module"),
                        }
                    } else {
                        for m in fx.iter_mut() {
                            if m.place == "hidden" {
                                m.place = "factory";
                            }
                        }
                    }
                    self.say("ok fxrestore")
                }
                _ => self.say(&format!("? {c}")),
            }
        }

        fn take(&mut self, data: &[u8]) {
            for &b in data {
                if let Some((len, crc, buf)) = self.upload.as_mut() {
                    buf.push(b);
                    if buf.len() == *len {
                        let (crc, mut buf) = (*crc, std::mem::take(buf));
                        self.upload = None;
                        if std::mem::take(&mut self.fxput) {
                            let info = fw_fx::inspect(&buf);
                            match info {
                                _ if fw_convert::crc32(&buf) != crc => self.say("err fxput crc"),
                                Ok(i) if i.blocked.is_none() => {
                                    let fx = self.fx.as_mut().unwrap();
                                    fx.retain(|m| m.id != i.id || m.place != "installed");
                                    fx.push(SimFx { num: i.num, val: i.num, kind: i.kind, place: "installed", ver: i.version, id: i.id.clone(), name: i.name.clone(), knobs: "knobs=0".into() });
                                    self.say(&format!("ok fxput num={} id={}", i.num, i.id));
                                }
                                _ => self.say("err fxput bad module"),
                            }
                            continue;
                        }
                        if let Some(a) = self.dw.take() {
                            if self.garble > 0 {
                                self.garble -= 1;
                                buf[0] ^= 0xFF;
                            }
                            if fw_convert::crc32(&buf) != crc {
                                self.say("err datawrite crc");
                            } else {
                                self.flash.as_mut().unwrap()[a as usize..a as usize + buf.len()].copy_from_slice(&buf);
                                self.written.push(a);
                                self.say("ok datawrite");
                            }
                            continue;
                        }
                        if fw_convert::crc32(&buf) != crc {
                            self.say("err upload crc");
                        } else if &buf[..4] != b"OSSB" {
                            self.say("err upload header");
                        } else {
                            let kind = u32::from_le_bytes(buf[8..12].try_into().unwrap());
                            let name: String = buf[24..72].iter().take_while(|&&c| c != 0).map(|&c| c as char).collect();
                            self.last_upload = Some((kind, name.clone()));
                            self.last_image = buf.clone();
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
            Box::new(move |_| Some(("/dev/ttyACM9".into(), Ok(Box::new(fake.clone()) as Box<dyn Port>)))),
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
        assert_eq!(r.got(), ["help", "version", "slots", "slots ir", "presets", "settings", "themes", "cc", "cc targets", "theme_colors", "fxlist"]);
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
        assert!(s.modules.is_none() && s.fx_store.is_none(), "older firmware: no modules (`? fxlist`)");
    }

    fn fx_rig() -> Rig {
        rig_with(Sim { fx: Some(sim_modules()), ..Sim::new() })
    }

    #[test]
    fn modules_are_read_on_connecting() {
        let r = fx_rig();
        let got = r.got();
        assert_eq!(&got[got.len() - 7..], ["fxlist", "fxinfo 0", "fxinfo 1", "fxinfo 2", "fxinfo 3", "fxinfo 4", "fxinfo 5"]);
        let s = r.state();
        assert_eq!(s.fx_store.as_ref().map(|x| (x.count, x.used, x.places, x.max)), Some((6, 1, 63, Some(32704))));
        let m = s.modules.unwrap();
        assert_eq!(m.len(), 6);
        assert_eq!((m[1].val, m[1].kind, m[1].place.as_str(), m[1].name.as_str()), (1, fw_fx::K_OD, "factory", "Red Comp"));
        assert_eq!(m[1].num, fw_fx::number("os.red-comp"));
        let t = &m[5];
        assert_eq!((t.num, t.place.as_str(), t.name.as_str(), t.author.as_str(), t.ver), (fw_fx::number("jane.tremolo"), "installed", "Jane's Tremolo", "Open Stomp", 2));
        assert_eq!(t.knobs[1].labels, ["Sine", "Square"]);
    }

    #[test]
    fn modules_are_asked_for_again_when_the_pedal_doesnt_answer() {
        let deaf = BTreeMap::from([("fxlist".to_string(), 1), ("fxinfo 2".to_string(), 1)]);
        let r = rig_with(Sim { fx: Some(sim_modules()), deaf, ..Sim::new() });
        let got = r.got();
        assert_eq!(&got[got.len() - 9..], ["fxlist", "fxlist", "fxinfo 0", "fxinfo 1", "fxinfo 2", "fxinfo 2", "fxinfo 3", "fxinfo 4", "fxinfo 5"]);
        assert_eq!(r.state().modules.map(|m| m.len()), Some(6), "a late pedal isn't older firmware");
    }

    #[test]
    fn a_module_list_that_cant_be_read_keeps_the_last_one() {
        let mut r = fx_rig();
        r.got();
        r.sim.lock().unwrap().deaf.insert("fxinfo 3".into(), READ_TRIES);
        r.w.refresh(true).unwrap();
        let got = r.got();
        assert_eq!(got.iter().filter(|c| *c == "fxinfo 3").count(), READ_TRIES);
        assert!(!got.iter().any(|c| c == "fxinfo 4"), "gives up on the list");
        assert_eq!(r.state().modules.map(|m| m.len()), Some(6), "the list read before stays");
    }

    #[test]
    fn installing_a_module() {
        let mut r = fx_rig();
        let dir = tempdir("fx-install");
        let path = dir.join("fuzz.osfx");
        let bytes = fw_fx::tests::fuzz();
        std::fs::write(&path, &bytes).unwrap();
        r.got();
        r.w.run_job(Job::FxInstall { path: path.to_string_lossy().into() });
        let got = r.got();
        assert_eq!(got[0], format!("fxput {} {}", bytes.len(), fw_convert::crc32(&bytes)));
        assert_eq!(got[1], "fxlist", "then the list again");
        let s = r.state();
        let m = s.modules.unwrap();
        let fuzz = m.iter().find(|x| x.id == "jane.fuzz-face").unwrap();
        assert_eq!((fuzz.num, fuzz.kind, fuzz.place.as_str(), fuzz.ver), (fw_fx::number("jane.fuzz-face"), fw_fx::K_OD, "installed", 3));
        let msg = s.message.unwrap();
        assert!(!msg.error && msg.text.contains("Installed Fuzz Face (version 3)") && msg.text.contains("OD/FX"), "{}", msg.text);

        // the same id again replaces it
        r.w.run_job(Job::FxInstall { path: path.to_string_lossy().into() });
        assert_eq!(r.state().modules.unwrap().iter().filter(|x| x.id == "jane.fuzz-face").count(), 1);
    }

    #[test]
    fn modules_the_pedal_wont_take_are_not_sent() {
        let mut r = fx_rig();
        let dir = tempdir("fx-refuse");
        let mut bad = fw_fx::tests::fuzz();
        *bad.last_mut().unwrap() ^= 1;
        let damaged = dir.join("damaged.osfx");
        std::fs::write(&damaged, &bad).unwrap();
        let wav = dir.join("not.osfx");
        std::fs::write(&wav, b"RIFF0000WAVEfmt ").unwrap();
        r.got();
        for p in [&damaged, &wav, &dir.join("missing.osfx")] {
            r.w.run_job(Job::FxInstall { path: p.to_string_lossy().into() });
            assert!(r.state().message.unwrap().error, "{}", p.display());
        }
        assert!(r.got().is_empty(), "nothing sent");
        assert!(r.state().message.unwrap().text.contains("Couldn't read"));

        // firmware without modules: not even tried
        let mut old = rig();
        old.got();
        old.w.run_job(Job::FxInstall { path: dir.join("missing.osfx").to_string_lossy().into() });
        assert!(old.got().is_empty());
        assert!(old.state().message.unwrap().text.contains("build 77"));
    }

    #[test]
    fn deleting_hiding_and_restoring_modules() {
        let mut r = fx_rig();
        r.got();
        let trem = fw_fx::number("jane.tremolo");
        r.w.run_job(Job::FxDelete { num: trem });
        assert_eq!(r.got()[0], format!("fxdel {trem}"));
        let s = r.state();
        assert!(!s.modules.unwrap().iter().any(|m| m.num == trem), "an installed module is gone");
        assert_eq!(s.message.unwrap().text, "Deleted Jane's Tremolo.");

        // a factory module is hidden (Red Comp: OD/FX 1)
        r.w.run_job(Job::FxDelete { num: fw_fx::number("os.red-comp") });
        let s = r.state();
        assert_eq!(s.modules.unwrap().iter().find(|m| m.id == "os.red-comp").unwrap().place, "hidden");
        assert!(s.message.unwrap().text.starts_with("Deleted Red Comp."));

        // one back (and only that one), then every one
        let chorus = fw_fx::number("os.chorus");
        r.w.run_job(Job::FxDelete { num: chorus });
        r.got();
        r.w.run_job(Job::FxRestore { num: Some(fw_fx::number("os.red-comp")) });
        assert_eq!(r.got()[0], format!("fxrestore {}", fw_fx::number("os.red-comp")));
        let s = r.state();
        let place = |id: &str| s.modules.as_ref().unwrap().iter().find(|m| m.id == id).unwrap().place.clone();
        assert_eq!((place("os.red-comp").as_str(), place("os.chorus").as_str()), ("factory", "hidden"));
        assert_eq!(s.message.unwrap().text, "Installed Red Comp again.");
        r.w.run_job(Job::FxRestore { num: Some(fw_fx::number("os.red-comp")) });
        assert!(r.state().message.unwrap().error, "not hidden: the pedal says no");

        r.w.run_job(Job::FxRestore { num: None });
        let s = r.state();
        assert!(s.modules.unwrap().iter().all(|m| m.place != "hidden"));
        assert!(!s.message.unwrap().error);

        r.w.run_job(Job::FxDelete { num: 12345 });
        assert!(r.state().message.unwrap().error);
    }

    #[test]
    fn module_jobs_come_from_the_frontend_as_json() {
        let j: Job = serde_json::from_str(r#"{"type":"fxInstall","path":"/x/a.osfx"}"#).unwrap();
        assert!(matches!(j, Job::FxInstall { path } if path == "/x/a.osfx"));
        let j: Job = serde_json::from_str(r#"{"type":"fxDelete","num":8754321}"#).unwrap();
        assert!(matches!(j, Job::FxDelete { num: 8754321 }));
        assert!(matches!(serde_json::from_str::<Job>(r#"{"type":"fxRestore"}"#).unwrap(), Job::FxRestore { num: None }));
        assert!(matches!(serde_json::from_str::<Job>(r#"{"type":"fxRestore","num":77}"#).unwrap(), Job::FxRestore { num: Some(77) }));
    }

    #[test]
    fn the_screen_is_mirrored_band_by_band() {
        let frame: Vec<u8> = (0..SCREEN_W * SCREEN_H * 2).map(|i| (i * 7 % 251) as u8).collect();
        let mut r = rig_with(Sim { fb: Some(frame.clone()), ..Sim::new() });
        r.got();
        let round = |r: &mut Rig| {
            r.w.screen_at = Instant::now() - Duration::from_secs(1);
            r.w.poll(Duration::from_millis(5));
        };
        // closed: nothing is asked
        round(&mut r);
        assert!(r.got().is_empty());
        // open: everything the first time, in one run
        r.w.shared.screen_on.store(true, Ordering::SeqCst);
        round(&mut r);
        assert_eq!(r.got(), ["fbsum", "fb 0 30"]);
        assert_eq!(r.w.shared.screen.lock().unwrap().frame, frame);
        assert!(r.events.lock().unwrap().iter().any(|e| matches!(e, Event::Screen(1))));
        // then only the bands that changed, in runs
        let mut f2 = frame.clone();
        for i in [5 * SCREEN_BAND_BYTES + 10, 6 * SCREEN_BAND_BYTES + 3, 20 * SCREEN_BAND_BYTES] {
            f2[i] ^= 0xFF;
        }
        r.sim.lock().unwrap().fb = Some(f2.clone());
        round(&mut r);
        assert_eq!(r.got(), ["fbsum", "fb 5 2", "fb 20 1"]);
        assert_eq!(r.w.shared.screen.lock().unwrap().frame, f2);
        round(&mut r);
        assert_eq!(r.got(), ["fbsum"]);
        // a screenshot: a PNG of the right size
        let png = screen_png(&f2);
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&png[12..24], b"IHDR\0\0\x01\x40\0\0\0\xf0");
    }

    #[test]
    fn screen_sharing_off_on_the_pedal_is_said_and_asked_again() {
        let frame = vec![7u8; SCREEN_W * SCREEN_H * 2];
        let mut r = rig_with(Sim { fb: Some(frame.clone()), fb_disabled: true, ..Sim::new() });
        r.got();
        r.w.shared.screen_on.store(true, Ordering::SeqCst);
        r.w.screen_at = Instant::now() - Duration::from_secs(1);
        r.w.poll(Duration::from_millis(5));
        assert_eq!(r.got(), ["fbsum"]);
        let s = r.state();
        assert!(s.screen_disabled && s.screen_note.unwrap().contains("Screen sharing"));
        // not every 70 ms while it's off
        r.w.poll(Duration::from_millis(5));
        assert!(r.got().is_empty());
        // turned on: the screen comes, the note goes
        r.sim.lock().unwrap().fb_disabled = false;
        r.w.screen_at = Instant::now() - Duration::from_secs(1);
        r.w.poll(Duration::from_millis(5));
        assert_eq!(r.got(), ["fbsum", "fb 0 30"]);
        let s = r.state();
        assert!(!s.screen_disabled && s.screen_note.is_none());
        assert_eq!(r.w.shared.screen.lock().unwrap().frame, frame);
    }

    #[test]
    fn older_firmware_gets_a_note_instead_of_a_screen() {
        let mut r = rig();
        r.got();
        r.w.shared.screen_on.store(true, Ordering::SeqCst);
        r.w.screen_at = Instant::now() - Duration::from_secs(1);
        r.w.poll(Duration::from_millis(5));
        assert_eq!(r.got(), ["fbsum"]);
        assert!(r.state().screen_note.unwrap().contains("update it"));
        r.w.screen_at = Instant::now() - Duration::from_secs(1);
        r.w.poll(Duration::from_millis(5));
        assert!(r.got().is_empty());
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
        let j: Job = serde_json::from_str(r#"{"type":"makeLight","slot":3}"#).unwrap();
        assert!(matches!(j, Job::MakeLight { slot: 3 }));
        let j: Job = serde_json::from_str(r#"{"type":"makeLightAll"}"#).unwrap();
        assert!(matches!(j, Job::MakeLightAll));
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
    fn a_port_another_program_has_open_is_reported_as_busy() {
        // issue #52: busy -> usb_busy and a message saying why; unplugged meanwhile -> cleared
        let step = Arc::new(Mutex::new(0));
        let st = step.clone();
        let mut w = Worker::new(
            Box::new(|_| {}),
            Box::new(move |_| match *st.lock().unwrap() {
                0 => Some(("/dev/ttyACM9".into(), Err(std::io::Error::new(ErrorKind::ResourceBusy, "busy")))),
                _ => None,
            }),
            Shared::new(),
        );
        w.connect();
        let s = w.state().clone();
        assert!(s.usb_busy && !s.usb_denied && !s.connected);
        assert!(s.message.unwrap().text.contains("another program has it open"));
        *step.lock().unwrap() = 1;
        w.connect();
        assert!(!w.state().usb_busy);
    }

    #[test]
    fn remote_and_diagnostics() {
        let mut r = rig();
        r.got();
        r.w.batch(vec![
            Job::Ui { action: "cw".into(), count: Some(3) },
            Job::Ui { action: "ccw".into(), count: None },
            Job::Ui { action: "fsl".into(), count: None },
            Job::Ui { action: "fshold".into(), count: None },
            Job::Ui { action: "reboot".into(), count: None },
            Job::Perf,
            Job::Bench { steps: 20 },
        ]);
        assert_eq!(r.got(), ["ui cw 3", "ui ccw 1", "ui fsl", "ui fshold", "perf", "perf bench 20"]);
        let s = r.state();
        assert_eq!(s.perf.as_deref(), Some("fb_mem=3 dly_mem=3 lcd_dma=on(works) lcd_diff=on"));
        assert!(s.bench.unwrap().starts_with("n=20 draw_ms"));
    }

    #[test]
    fn flash_crcs_tell_which_backup_is_this_pedals() {
        let regions = vec![("boot".to_string(), 0u32, 0x10000u32), ("config".to_string(), 0x10000, 0x10000)];
        let flash: Vec<u8> = (0..0x20000u32).map(|i| (i * 7) as u8).collect();
        let mut r = rig_with(Sim { flash: Some(flash.clone()), ..Sim::new() });
        r.got();
        let (tx, rx) = mpsc::channel();
        r.w.run_job(Job::FlashCrc { regions: regions.clone(), reply: tx });
        let crcs = rx.recv().unwrap().unwrap();
        assert_eq!(crcs, vec![("boot".into(), fw_convert::crc32(&flash[..0x10000])), ("config".into(), fw_convert::crc32(&flash[0x10000..]))]);
        assert_eq!(r.got(), ["flashcrc 0 65536", "flashcrc 65536 65536"]);
        // an older build: it can't tell, and nothing else happens
        let mut r = rig();
        let (tx, rx) = mpsc::channel();
        r.w.run_job(Job::FlashCrc { regions, reply: tx });
        assert!(rx.recv().unwrap().unwrap_err().contains("build 66"));
        assert!(r.state().connected && r.state().message.is_none());
    }

    /// A pedal on Open Stomp `build` with a whole 16 MB flash, and a fresh Data folder.
    fn data_rig(tag: &str, build: u32) -> (Rig, Vec<u8>, PathBuf) {
        let flash: Vec<u8> = (0..0x100_0000u32).map(|i| (i.wrapping_mul(2654435761) >> 13) as u8).collect();
        let sim = Sim { flash: Some(flash.clone()), version: Some(format!("0.9.0 build {build} model=3")), ..Sim::new() };
        let r = rig_with(sim);
        let dir = tempdir(tag);
        *r.w.shared.data_dir.lock().unwrap() = Some(dir.clone());
        (r, flash, dir)
    }

    fn files(dir: &Path) -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).collect();
        v.sort();
        v
    }

    fn area_of(flash: &[u8], a: usize) -> &[u8] {
        let (o, l) = fw_data::AREAS[a];
        &flash[o as usize..(o + l) as usize]
    }

    #[test]
    fn data_backup_reads_both_areas_exactly() {
        let (mut r, flash, dir) = data_rig("data-backup", 66);
        r.got();
        r.w.run_job(Job::DataBackup);
        let m = r.state().message.unwrap();
        assert!(!m.error, "{}", m.text);
        let got = r.got();
        assert_eq!(&got[..2], ["flashcrc 0 65536", "flashcrc 65536 65536"]);
        assert_eq!(got.iter().filter(|c| c.starts_with("flashread ")).count(), (0x49 + 0x12) * 0x10000 / 0x10000);
        assert!(got.iter().all(|c| !c.starts_with("datawrite")));
        // checked against the pedal's own CRCs, 256 KB at a time (area A's last piece: 0x680000, 64 KB)
        assert!(got.contains(&"flashcrc 6815744 65536".to_string()));
        assert!(got.iter().filter_map(|c| c.strip_prefix("flashcrc ")).all(|c| c.split(' ').nth(1).unwrap().parse::<u32>().unwrap() <= 0x4_0000));
        let saved = files(&dir);
        assert_eq!(saved.len(), 1);
        let (meta, areas) = fw_data::read_file(&saved[0]).unwrap();
        assert!(areas[0] == area_of(&flash, 0) && areas[1] == area_of(&flash, 1));
        assert_eq!((meta.build, meta.model_id, meta.model.as_deref()), (Some(66), Some(3), Some("Tiny Stomp")));
        assert!(meta.same_unit(&[("boot".into(), fw_convert::crc32(&flash[..0x10000])), ("config".into(), fw_convert::crc32(&flash[0x10000..0x20000]))]));
        assert!(meta.summary.nam.iter().any(|(n, _)| *n == 1));
        let name = saved[0].file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with("tiny-stomp-") && name.ends_with(".osdata"));
        assert_eq!(r.state().last_data_backup.as_deref(), Some(name.as_str()));
        // again in the same minute: a second file, the first untouched
        let before = std::fs::read(&saved[0]).unwrap();
        r.w.run_job(Job::DataBackup);
        assert_eq!(files(&dir).len(), 2);
        assert!(std::fs::read(&saved[0]).unwrap() == before);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn data_backup_refuses_short_reads_old_builds_and_stops_on_cancel() {
        let (mut r, _, dir) = data_rig("data-short", 66);
        r.sim.lock().unwrap().short_read = true;
        r.w.run_job(Job::DataBackup);
        let m = r.state().message.unwrap();
        assert!(m.error && m.text.contains("65535 bytes came instead of 65536") && m.text.contains("Nothing was saved"), "{}", m.text);
        assert!(files(&dir).is_empty());
        // cancelled after three reads: nothing saved, nothing more read
        r.sim.lock().unwrap().short_read = false;
        r.sim.lock().unwrap().cancel_at = Some((3, r.w.shared.clone()));
        r.got();
        r.w.run_job(Job::DataBackup);
        assert!(r.state().message.unwrap().text.contains("cancelled"));
        assert_eq!(r.got().iter().filter(|c| c.starts_with("flashread")).count(), 3);
        assert!(files(&dir).is_empty());
        // build 65: a clear message, nothing asked
        let (mut r, _, dir2) = data_rig("data-old", 65);
        r.got();
        r.w.run_job(Job::DataBackup);
        assert!(r.state().message.unwrap().text.contains("build 66 or later"));
        assert!(r.got().is_empty());
        let _ = std::fs::remove_dir_all(dir);
        let _ = std::fs::remove_dir_all(dir2);
    }

    /// A data backup of the rig's pedal, made through the worker.
    fn backed_up(r: &mut Rig, dir: &Path) -> String {
        r.w.run_job(Job::DataBackup);
        assert!(!r.state().message.unwrap().error);
        r.got();
        files(dir)[0].to_string_lossy().into_owned()
    }

    #[test]
    fn data_restore_writes_only_the_blocks_that_differ() {
        let (mut r, flash, dir) = data_rig("data-restore", 67);
        let path = backed_up(&mut r, &dir);
        // the official firmware's trip: area A rewritten in two places, one sector of area B too
        {
            let mut s = r.sim.lock().unwrap();
            let f = s.flash.as_mut().unwrap();
            for b in &mut f[0x20_5000..0x20_9000] {
                *b = 0xFF;
            }
            f[0x68_FFFF] ^= 1;
            f[0xEE_4100] ^= 0x80;
            s.garble = 1; // the first block arrives damaged: sent again
        }
        r.w.run_job(Job::DataRestore { path: path.clone(), allow_other: false });
        let m = r.state().message.unwrap();
        assert!(!m.error, "{}", m.text);
        // (+ the block holding the crash record, which a restore leaves erased: the backup's old record isn't put back)
        assert!(m.text.contains("5 blocks written") && m.text.contains(fw_data::RESTART), "{}", m.text);
        let s = r.sim.lock().unwrap();
        assert_eq!(s.written, [0x20_4000, 0x20_8000, 0x68_C000, 0xEE_4000, 0xF5_8000]);
        let mut want = flash.clone();
        want[fw_data::CRASH_SECTOR as usize..fw_data::CRASH_SECTOR as usize + 0x1000].fill(0xFF);
        assert!(flash[fw_data::CRASH_SECTOR as usize..][..0x1000].iter().any(|&b| b != 0xFF));
        assert!(s.flash.as_ref().unwrap() == &want);
        let dws: Vec<&String> = s.got.iter().filter(|c| c.starts_with("datawrite")).collect();
        assert_eq!(dws.len(), 6);
        assert!(s.got.iter().filter(|c| c.starts_with("flashcrc")).count() >= fw_data::blocks().len());
        drop(s);
        assert!(r.state().restart_needed);
        // until it restarts, nothing else goes to the pedal
        r.got();
        r.w.run_job(Job::SavePreset { preset: 3, name: "x".into() });
        assert_eq!(r.state().message.unwrap().text, fw_data::RESTART);
        assert!(r.got().is_empty());
        // the same again: nothing to write
        r.w.run_job(Job::DataRestore { path, allow_other: false });
        assert!(r.state().message.unwrap().text.contains("nothing was written"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn data_restore_refuses_old_builds_other_pedals_and_damaged_files() {
        // made on build 67, put back on a pedal that runs 66: nothing sent
        let (mut r, _, dir) = data_rig("data-refuse", 67);
        let path = backed_up(&mut r, &dir);
        r.sim.lock().unwrap().version = Some("0.9.0 build 66 model=3".into());
        r.w.run_job(Job::Refresh);
        r.got();
        r.w.run_job(Job::DataRestore { path: path.clone(), allow_other: false });
        assert!(r.state().message.unwrap().text.contains("build 67 or later"));
        assert!(r.got().is_empty());
        // another pedal (its unit config differs): only when confirmed
        r.sim.lock().unwrap().version = Some("0.9.0 build 67 model=3".into());
        r.w.run_job(Job::Refresh);
        r.sim.lock().unwrap().flash.as_mut().unwrap()[0x10010] ^= 1;
        r.got();
        r.w.run_job(Job::DataRestore { path: path.clone(), allow_other: false });
        assert!(r.state().message.unwrap().text.contains("another pedal"));
        assert!(r.got().iter().all(|c| !c.starts_with("datawrite")));
        r.w.run_job(Job::DataRestore { path: path.clone(), allow_other: true });
        assert!(!r.state().message.unwrap().error);
        // a damaged file: refused before anything is asked
        let bad = dir.join("bad.osdata");
        let mut z = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
        let mut w = zip::ZipWriter::new(std::fs::File::create(&bad).unwrap());
        for i in 0..z.len() {
            let mut e = z.by_index(i).unwrap();
            let name = e.name().unwrap().to_string();
            let mut d = Vec::new();
            e.read_to_end(&mut d).unwrap();
            if name == "area-00200000.bin" {
                d[5] ^= 1;
            }
            w.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(&d).unwrap();
        }
        w.finish().unwrap();
        let (mut r, _, dir2) = data_rig("data-bad", 67);
        r.got();
        r.w.run_job(Job::DataRestore { path: bad.to_string_lossy().into_owned(), allow_other: true });
        assert!(r.state().message.unwrap().text.contains("can't be used"));
        assert!(r.got().is_empty());
        let _ = std::fs::remove_dir_all(dir);
        let _ = std::fs::remove_dir_all(dir2);
    }

    #[test]
    fn data_restore_cancelled_between_blocks_still_says_restart() {
        let (mut r, _, dir) = data_rig("data-cancel", 67);
        let path = backed_up(&mut r, &dir);
        {
            let mut s = r.sim.lock().unwrap();
            for b in &mut s.flash.as_mut().unwrap()[0x30_0000..0x31_0000] {
                *b = 0;
            }
            s.cancel_at = Some((2, r.w.shared.clone()));
        }
        r.w.run_job(Job::DataRestore { path, allow_other: false });
        let m = r.state().message.unwrap();
        assert!(m.error && m.text.contains("Stopped part way") && m.text.contains(fw_data::RESTART), "{}", m.text);
        assert_eq!(r.sim.lock().unwrap().written, [0x30_0000, 0x30_4000]);
        assert!(r.state().restart_needed);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn datawrite_outside_the_data_areas_is_refused_without_ready() {
        let (mut r, flash, dir) = data_rig("data-range", 67);
        let link = r.w.link.as_mut().unwrap();
        for off in [0x4_0000u32, 0x68_C000 + 0x4000, 0x20_0800] {
            assert_eq!(link.datawrite(off, &[0u8; 0x4000]).unwrap(), Err("datawrite range".to_string()));
        }
        let s = r.sim.lock().unwrap();
        assert!(s.written.is_empty() && s.flash.as_ref().unwrap() == &flash);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A pedal on Open Stomp build 67 with erased flash holding these presets (0-based number, preset) and slot images
    /// (0-based slot, image); its lists read from the flash.
    fn preset_pedal(presets: &[(usize, Preset)], nam: &[(usize, &[u8])], ir: &[(usize, &[u8])]) -> Rig {
        pedal_on(67, presets, nam, ir, &[])
    }

    /// As [`preset_pedal`], on Open Stomp `build`, with these blobs in NAM slots' Light sector (0-based slot, bytes).
    fn pedal_on(build: u32, presets: &[(usize, Preset)], nam: &[(usize, &[u8])], ir: &[(usize, &[u8])], light: &[(usize, &[u8])]) -> Rig {
        let mut flash = vec![0xFFu8; 0x100_0000];
        for (i, b) in light {
            let o = (fw_presets::slot_offset(Kind::Nam, *i) + fw_light::LIGHT_OFF) as usize;
            flash[o..o + b.len()].copy_from_slice(b);
        }
        let mut sim = Sim { version: Some(format!("0.9.0 build {build} model=1")), flash_presets: true, ..Sim::new() };
        sim.nam = vec![None; 100];
        sim.ir = vec![None; 100];
        for (i, p) in presets {
            let o = fw_presets::preset_offset(*i) as usize;
            flash[o..o + 4096].copy_from_slice(&p.sector().unwrap());
        }
        for (kind, list) in [(Kind::Nam, nam), (Kind::Ir, ir)] {
            for (i, img) in list {
                let o = fw_presets::slot_offset(kind, *i) as usize;
                flash[o..o + img.len()].copy_from_slice(img);
                let name = fw_presets::parse_header(kind, img).unwrap().name;
                if kind == Kind::Nam { sim.nam[*i] = Some(name) } else { sim.ir[*i] = Some(name) }
            }
        }
        sim.flash = Some(flash);
        rig_with(sim)
    }

    fn preset(name: &str, values: &[(&str, f32)]) -> Preset {
        Preset { name: name.into(), values: values.iter().map(|(k, v)| (k.to_string(), *v)).collect() }
    }

    fn flash_preset(r: &Rig, i: usize) -> Option<Preset> {
        let s = r.sim.lock().unwrap();
        let o = fw_presets::preset_offset(i) as usize;
        Preset::parse(&s.flash.as_ref().unwrap()[o..o + 4096])
    }


    /// A NAM slot image holding a small model the pedal can play.
    fn light_model(name: &str, seed: u64) -> (Vec<u8>, u32) {
        let payload = fw_light::tests::synthetic(3, &[(3, 1), (3, 2), (3, 4)], 2, seed);
        (fw_convert::slot_image(fw_presets::kind_code(Kind::Nam), &payload, name, -12.0), fw_convert::crc32(&payload))
    }

    /// A build 73 pedal with models in NAM slots 1, 5 and 8 (0, 4, 7 here): slot 5's has Light data, slot 8 has Light
    /// data made for another model. Light data is made quickly.
    fn light_rig(build: u32) -> (Rig, [u32; 3]) {
        let ((a, ca), (b, cb), (c, cc)) = (light_model("Amp A", 1), light_model("Amp B", 2), light_model("Amp C", 3));
        let v = (0..=fw_light::SEGMENTS).map(|i| i as f32 / 64.0 - 0.5).collect();
        let some = fw_light::Light { g1: vec![0.5; 4], g2: vec![1.0; 4], v, b: 0.0 };
        let (good, other) = (fw_light::blob(cb, &some), fw_light::blob(0x1234_5678, &some));
        let mut r = pedal_on(build, &[], &[(0, &a), (4, &b), (7, &c)], &[], &[(4, &good), (7, &other)]);
        r.w.light_opts = fw_light::Options {
            fit: fw_light::FitOptions { steps: 4, batch: 2, seg: 4200, warm: 256, ..fw_light::FitOptions::default() },
            signal: Some(fw_light::tests::signal(12000)),
        };
        (r, [ca, cb, cc])
    }

    fn light_at(r: &Rig, slot: usize) -> Vec<u8> {
        let o = (fw_presets::slot_offset(Kind::Nam, slot) + fw_light::LIGHT_OFF) as usize;
        r.sim.lock().unwrap().flash.as_ref().unwrap()[o..o + fw_light::LIGHT_MAX].to_vec()
    }

    #[test]
    fn light_status_is_read_with_the_slots() {
        let (mut r, _) = light_rig(73);
        let s = r.state();
        assert_eq!(s.nam_light.len(), 100);
        assert_eq!((s.nam_light[0], s.nam_light[4], s.nam_light[7], s.nam_light[1]), (Some(false), Some(true), Some(false), None));
        // only slots whose name changed are read again
        r.got();
        r.w.run_job(Job::Delete { kind: Kind::Nam, slot: 7 });
        assert!(r.got().iter().all(|c| !c.starts_with("flashread")));
        assert_eq!(r.state().nam_light[7], None);
        // everything on Refresh: a header and the Light data's head per used slot
        r.w.run_job(Job::Refresh);
        let reads: Vec<String> = r.got().into_iter().filter(|c| c.starts_with("flashread")).collect();
        let at = fw_presets::slot_offset(Kind::Nam, 4);
        assert_eq!(reads.len(), 4);
        assert!(reads.contains(&format!("flashread {at} 72")));
        assert!(reads.contains(&format!("flashread {} {}", at + fw_light::LIGHT_OFF, fw_light::HEAD)));
        // build 72: unknown, nothing read
        let (r, _) = light_rig(72);
        assert!(r.state().nam_light.is_empty());
        assert!(r.got().iter().all(|c| !c.starts_with("flashread")));
    }

    #[test]
    fn make_light_writes_the_slots_last_sector() {
        let (mut r, crcs) = light_rig(73);
        r.got();
        r.w.run_job(Job::MakeLight { slot: 0 });
        let m = r.state().message.unwrap();
        assert!(!m.error && m.text.contains("Saved a fitted filter for “Amp A” in slot 1"), "{}", m.text);
        let at = fw_presets::slot_offset(Kind::Nam, 0) + fw_light::LIGHT_OFF;
        assert_eq!(r.sim.lock().unwrap().written, [at]);
        assert!(r.got().contains(&format!("datawrite {at} 4096 {}", fw_convert::crc32(&light_at(&r, 0)))));
        let d = light_at(&r, 0);
        assert_eq!(fw_light::validate(&d, crcs[0]), Ok(()));
        let n = u32::from_le_bytes(d[8..12].try_into().unwrap()) as usize;
        assert!(d[n..].iter().all(|&b| b == 0xFF));
        // the model itself is untouched, and the status says so now
        let img = light_model("Amp A", 1).0;
        let o = fw_presets::slot_offset(Kind::Nam, 0) as usize;
        assert!(r.sim.lock().unwrap().flash.as_ref().unwrap()[o..o + img.len()] == img[..]);
        let s = r.state();
        assert_eq!(s.nam_light[0], Some(true));
        assert!(s.light_secs.is_some() && s.busy.is_none() && !s.cancellable);
        // progress was shown, with Stop
        let making = |s: &FwState| s.cancellable && s.busy.as_deref().is_some_and(|b| b.starts_with("Making the fitted filter for “Amp A”"));
        assert!(r.events.lock().unwrap().iter().any(|e| matches!(e, Event::State(s) if making(s))));
        // an empty slot
        r.w.run_job(Job::MakeLight { slot: 2 });
        assert!(r.state().message.unwrap().text.contains("slot 3 is empty"));
    }

    #[test]
    fn make_light_all_does_the_missing_ones_and_stops() {
        let (mut r, crcs) = light_rig(73);
        r.w.run_job(Job::MakeLightAll);
        let m = r.state().message.unwrap();
        assert!(!m.error && m.text == "Made fitted filters for 2 of 2 models.", "{}", m.text);
        let at = |i| fw_presets::slot_offset(Kind::Nam, i) + fw_light::LIGHT_OFF;
        assert_eq!(r.sim.lock().unwrap().written, [at(0), at(7)]);
        assert_eq!(fw_light::validate(&light_at(&r, 7), crcs[2]), Ok(()));
        assert!(r.state().nam_light.iter().flatten().all(|&l| l));
        r.w.run_job(Job::MakeLightAll);
        assert_eq!(r.state().message.unwrap().text, "Every saved model already has a fitted filter.");
        // Stop (pressed while the first model is read): nothing written
        let (mut r, _) = light_rig(73);
        r.sim.lock().unwrap().cancel_at = Some((2, r.w.shared.clone()));
        r.w.run_job(Job::MakeLightAll);
        assert_eq!(r.state().message.unwrap().text, "Made fitted filters for 0 of 2 models. Stopped.");
        assert!(r.sim.lock().unwrap().written.is_empty());
    }

    #[test]
    fn make_light_refuses_old_builds_bluetooth_and_large_models() {
        let (mut r, _) = light_rig(72);
        r.got();
        r.w.run_job(Job::MakeLight { slot: 0 });
        assert!(r.state().message.unwrap().text.contains("build 73 or later"));
        assert!(r.got().is_empty());
        let (mut r, _) = light_rig(73);
        r.w.link.as_mut().unwrap().slow = true;
        r.got();
        r.w.run_job(Job::MakeLightAll);
        assert!(r.state().message.unwrap().text.contains("needs the USB cable"));
        assert!(r.got().is_empty());
        // a model whose payload reaches into the Light data's sector
        let big = fw_convert::slot_image(1, &vec![0u8; 0x3000], "Big", -12.0);
        let mut r = pedal_on(73, &[], &[(3, &big)], &[], &[]);
        r.w.run_job(Job::MakeLight { slot: 3 });
        let m = r.state().message.unwrap();
        assert!(m.error && m.text.contains("too large"), "{}", m.text);
        assert!(r.sim.lock().unwrap().written.is_empty());
    }

    #[test]
    fn preset_export_reads_the_preset_and_the_models_it_uses() {
        let a = fw_presets::tests::model(Kind::Nam, "Amp A", 3, 9000);
        let b = fw_presets::tests::model(Kind::Ir, "Cab B", 5, 4000);
        let lead = preset("Lead", &[("drive", 0.8), ("amp_model", 4.0), ("cab_ir", 11.0), ("@drive", 1031.0), ("@drive", 2055.0)]);
        let usb = preset("USB", &[("cab_ir", 100.0)]); // amp_model missing: slot 1, which is empty
        let mut r = preset_pedal(&[(2, lead.clone()), (7, usb)], &[(4, &a)], &[(11, &b)]);
        let dir = tempdir("preset-export");
        r.got();
        let path = dir.join("lead.ospreset");
        r.w.run_job(Job::PresetExport { preset: 2, path: path.to_string_lossy().into_owned() });
        let m = r.state().message.unwrap();
        assert!(!m.error, "{}", m.text);
        let got = r.got();
        for c in [
            format!("flashread {} 4096", 0xF6_2000),
            format!("flashread {} 72", fw_presets::slot_offset(Kind::Nam, 4)),
            format!("flashread {} {}", fw_presets::slot_offset(Kind::Nam, 4), a.len()),
            format!("flashread {} {}", fw_presets::slot_offset(Kind::Ir, 11), b.len()),
        ] {
            assert!(got.contains(&c), "{c} not in {got:?}");
        }
        let pack = fw_presets::read_file(&path).unwrap();
        assert!(pack.single);
        let e = &pack.presets[0];
        assert_eq!((e.number, e.preset()), (Some(3), lead));
        assert_eq!((e.nam.as_ref().unwrap().slot, e.ir.as_ref().unwrap().slot), (5, 12));
        assert!(pack.slots["nam.osslot"].1 == a && pack.slots["ir.osslot"].1 == b);
        // the USB IR and the empty NAM slot: exported without them, and said so
        let path2 = dir.join("usb.ospreset");
        r.w.run_job(Job::PresetExport { preset: 7, path: path2.to_string_lossy().into_owned() });
        let m = r.state().message.unwrap().text;
        assert!(m.contains("slot 1 is empty; not included") && m.contains("last USB upload; not included"), "{m}");
        let pack = fw_presets::read_file(&path2).unwrap();
        assert!(pack.presets[0].nam.is_none() && pack.presets[0].ir.is_none() && pack.slots.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn presets_round_trip_onto_a_pedal_with_other_slots() {
        let a = fw_presets::tests::model(Kind::Nam, "Amp A", 3, 9000);
        let b = fw_presets::tests::model(Kind::Ir, "Cab B", 5, 4000);
        let other = fw_presets::tests::model(Kind::Nam, "Other", 7, 500);
        let other_ir = fw_presets::tests::model(Kind::Ir, "Other IR", 9, 500);
        let one = preset("One", &[("amp_model", 4.0), ("cab_ir", 11.0), ("drive", 0.5)]);
        let three = preset("Three", &[("amp_model", 4.0), ("tone", 0.25)]); // cab_ir missing: IR slot 1, empty: not included
        let mut src = preset_pedal(&[(0, one.clone()), (2, three.clone())], &[(4, &a)], &[(11, &b)]);
        let dir = tempdir("preset-trip");
        let path = dir.join("all.ospresets").to_string_lossy().into_owned();
        src.w.run_job(Job::PresetExportAll { path: path.clone() });
        assert!(!src.state().message.unwrap().error);
        let pack = fw_presets::read_file(Path::new(&path)).unwrap();
        assert_eq!(pack.presets.len(), 2);
        assert_eq!(pack.slots.len(), 2, "the shared model once");

        // the other pedal: the same NAM model in slot 2, IR slot 1 taken by another; preset 1 used
        let mut dst = preset_pedal(&[(0, preset("Mine", &[]))], &[(0, &other), (1, &a)], &[(0, &other_ir)]);
        let plan = dst.w.import_plan(&path, ImportMode::Empty).unwrap().unwrap().1;
        assert_eq!(plan.problem, None);
        assert_eq!(plan.slots.iter().map(|s| (s.kind, s.reuse, s.slot)).collect::<Vec<_>>(), [(Kind::Nam, true, 2), (Kind::Ir, false, 2)]);
        assert_eq!(plan.presets.iter().map(|p| p.to).collect::<Vec<_>>(), [2, 3]);
        dst.got();
        dst.w.run_job(Job::PresetImport { path: path.clone(), mode: ImportMode::Empty, confirm: false });
        let m = dst.state().message.unwrap();
        assert!(!m.error, "{}", m.text);
        let got = dst.got();
        assert_eq!(got.iter().filter(|c| c.starts_with("upload ")).count(), 1, "only the IR is new");
        assert!(got.contains(&"save 2".to_string()));
        let dws: Vec<&String> = got.iter().filter(|c| c.starts_with("datawrite")).collect();
        assert_eq!(dws.len(), 2);
        assert!(dws[0].starts_with(&format!("datawrite {} 4096 ", fw_presets::preset_offset(1))));
        // remapped: amp_model 4 -> 1 (slot 2), cab_ir 11 -> 1 (slot 2); the rest as exported
        assert_eq!(flash_preset(&dst, 1).unwrap(), preset("One", &[("amp_model", 1.0), ("cab_ir", 1.0), ("drive", 0.5)]));
        assert_eq!(flash_preset(&dst, 2).unwrap(), preset("Three", &[("amp_model", 1.0), ("tone", 0.25)]));
        {
            let s = dst.sim.lock().unwrap();
            let o = fw_presets::slot_offset(Kind::Ir, 1) as usize;
            assert!(s.flash.as_ref().unwrap()[o..o + b.len()] == b[..]);
            assert_eq!(s.written, [fw_presets::preset_offset(1), fw_presets::preset_offset(2)]);
        }
        let st = dst.state();
        assert_eq!(st.presets[1].as_deref(), Some("One"));
        assert_eq!(st.ir_slots[1].as_deref(), Some("Cab B"));
        assert!(!st.restart_needed, "a preset import needs no restart");

        // the numbers they had: preset 1 ("Mine") is replaced, only when confirmed
        dst.got();
        dst.w.run_job(Job::PresetImport { path: path.clone(), mode: ImportMode::Same, confirm: false });
        assert!(dst.state().message.unwrap().text.contains("confirm"));
        assert!(dst.got().iter().all(|c| !c.starts_with("datawrite") && !c.starts_with("upload")));
        dst.w.run_job(Job::PresetImport { path: path.clone(), mode: ImportMode::Same, confirm: true });
        assert!(!dst.state().message.unwrap().error);
        assert_eq!(flash_preset(&dst, 0).unwrap().name, "One");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn preset_import_refuses_full_pedals_damaged_files_and_old_builds_without_writing() {
        let a = fw_presets::tests::model(Kind::Nam, "Amp A", 3, 9000);
        let other = fw_presets::tests::model(Kind::Nam, "Other", 7, 500);
        let mut src = preset_pedal(&[(0, preset("One", &[("amp_model", 0.0)]))], &[(0, &a)], &[]);
        let dir = tempdir("preset-refuse");
        let path = dir.join("one.ospreset").to_string_lossy().into_owned();
        src.w.run_job(Job::PresetExport { preset: 0, path: path.clone() });
        assert!(!src.state().message.unwrap().error);
        // every NAM slot taken by other models
        let full: Vec<(usize, &[u8])> = (0..100).map(|i| (i, &other[..])).collect();
        let mut dst = preset_pedal(&[], &full, &[]);
        dst.got();
        dst.w.run_job(Job::PresetImport { path: path.clone(), mode: ImportMode::Empty, confirm: true });
        let m = dst.state().message.unwrap();
        assert!(m.error && m.text.contains("no empty NAM model slot") && m.text.contains("Nothing was imported"), "{}", m.text);
        assert!(dst.got().iter().all(|c| !c.starts_with("datawrite") && !c.starts_with("upload") && !c.starts_with("save")));
        // a damaged model in the file: refused before the pedal is asked anything
        let bad = dir.join("bad.ospreset");
        let mut z = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
        let mut w = zip::ZipWriter::new(std::fs::File::create(&bad).unwrap());
        for i in 0..z.len() {
            let mut e = z.by_index(i).unwrap();
            let name = e.name().unwrap().to_string();
            let mut d = Vec::new();
            e.read_to_end(&mut d).unwrap();
            if name == "nam.osslot" {
                d[500] ^= 1;
            }
            w.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(&d).unwrap();
        }
        w.finish().unwrap();
        let mut empty = preset_pedal(&[], &[], &[]);
        empty.got();
        empty.w.run_job(Job::PresetImport { path: bad.to_string_lossy().into_owned(), mode: ImportMode::Empty, confirm: true });
        let m = empty.state().message.unwrap().text;
        assert!(m.contains("can't be imported") && m.contains("damaged"), "{m}");
        assert!(empty.got().is_empty());
        // build 66: no import, nothing sent
        empty.sim.lock().unwrap().version = Some("0.9.0 build 66 model=1".into());
        empty.w.run_job(Job::Refresh);
        empty.got();
        empty.w.run_job(Job::PresetImport { path, mode: ImportMode::Empty, confirm: true });
        assert!(empty.state().message.unwrap().text.contains("build 67"));
        assert!(empty.got().is_empty());
        let _ = std::fs::remove_dir_all(dir);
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
            Box::new(move |usb_only| {
                if usb_only {
                    return None;
                }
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
        assert_eq!(r.got(), ["help", "version", "slots", "slots ir", "presets", "settings", "themes", "cc", "cc targets", "theme_colors", "fxlist"]);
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
    fn modules_are_installed_over_usb_only() {
        let (mut r, _) = ble_rig();
        r.sim.lock().unwrap().fx = Some(sim_modules());
        r.w.run_job(Job::Refresh);
        assert_eq!(r.state().modules.map(|m| m.len()), Some(6), "listed over Bluetooth too");
        r.got();
        r.w.run_job(Job::FxInstall { path: "/nonexistent/a.osfx".into() });
        assert!(r.got().is_empty());
        assert!(r.state().message.unwrap().text.contains("USB cable"));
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
        assert_eq!(r.got(), ["help", "version", "slots", "slots ir", "presets", "settings", "themes", "cc", "cc targets", "theme_colors", "fxlist"]);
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
    fn plugging_the_cable_in_moves_from_bluetooth_to_usb() {
        // issue #65: on Bluetooth, the pedal is looked for over USB only (never a second Bluetooth link); once the
        // cable is in, the USB port replaces the Bluetooth link and the pedal is read again over it
        let sim = Arc::new(Mutex::new(Sim::new()));
        let module = Arc::new(Mutex::new(fw_ble::tests::FakeModule::new(5000, 64).v50()));
        let cable = Arc::new(AtomicBool::new(false));
        let ble_opened = Arc::new(Mutex::new(0));
        let (s, m, c, b) = (sim.clone(), module.clone(), cable.clone(), ble_opened.clone());
        let mut w = Worker::new(
            Box::new(|_| {}),
            Box::new(move |usb_only| {
                if c.load(Ordering::SeqCst) {
                    return Some(("/dev/ttyACM9".into(), Ok(Box::new(Fake(s.clone())) as Box<dyn Port>)));
                }
                if usb_only {
                    return None;
                }
                *b.lock().unwrap() += 1;
                let mut p = fw_ble::TunnelPort::new(OverBle { sim: s.clone(), module: m.clone() });
                p.start().unwrap();
                Some(("Open Stomp (Bluetooth)".into(), Ok(Box::new(p) as Box<dyn Port>)))
            }),
            Shared::new(),
        );
        w.connect();
        assert_eq!(w.state().transport, Some(Transport::Bluetooth));
        sim.lock().unwrap().got.clear();

        // no cable yet: Bluetooth stays, and isn't opened again
        w.move_to_usb();
        assert_eq!(w.state().transport, Some(Transport::Bluetooth));
        assert!(w.link.as_ref().unwrap().slow);
        assert_eq!(*ble_opened.lock().unwrap(), 1);

        cable.store(true, Ordering::SeqCst);
        w.move_to_usb();
        let st = w.state().clone();
        assert!(st.connected);
        assert_eq!((st.port.as_deref(), st.transport), (Some("/dev/ttyACM9"), Some(Transport::Usb)));
        assert!(!w.link.as_ref().unwrap().slow);
        assert_eq!(sim.lock().unwrap().got[..2], ["help", "version"], "read again over USB");
        assert_eq!(st.presets[6].as_deref(), Some("Big Muff Lead"));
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
