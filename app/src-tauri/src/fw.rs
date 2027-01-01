//! Open Stomp custom firmware: find a pedal running it (USB serial on 3962:2000, the pedal's own ID; 1209:0001 up to build 69), follow its status
//! line, and drive every feature it offers over USB: live parameters, chain order, presets, settings, themes,
//! the NAM / IR slots (single and bulk import), scenes, the looper, the remote buttons and the display diagnostics.
//! Runs beside the MIDI hub: the stock firmware has no serial port, so at most one of them is connected. (From v41
//! the custom firmware also has a USB MIDI port, named "Open Stomp …": the hub's `is_stomp_port` (JME / SORAN /
//! STOMPBOX) doesn't take it for a stock pedal.)
//!
//! Protocol (open-stomp-firmware: firmware/apps/v7-ui/commands.h `command()`, tools/oslink.py): text lines; the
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
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::fw_ble;
use crate::fw_convert;
use crate::fw_data::{self, DataMeta, DataStore, Summary};
use crate::fw_fx;
use crate::fw_light;
use crate::fw_log::{self, Entry, Topic};
use crate::fw_presets::{self, ImportMode, ImportPlan, Preset, PresetEntry, SlotHeader};
use crate::fw_pack;
use crate::fw_proto::{self as proto, PRESETS};
use crate::fw_shell;

// The parts with a job of their own; this file keeps the state, the jobs' dispatch and the small jobs.
mod crashes; // the crashes saved on the pedal, and why a shell stopped
mod doom; // Doom on the pedal (build 189, USB)
mod flash; // data backups, preset export and import: reading and writing the pedal's flash (build 66 on, USB)
mod light; // the Amp's fitted filters (Light data), made here and written beside their model
mod looper; // build 140: the loop as a WAV file, its waveform
mod link; // the serial link (USB or Bluetooth) and finding the pedal
mod screen; // screen mirroring
mod shells; // UI shells: the list, installing, choosing, removing and their settings

use link::{Link, complaint, find_port, open_usb};
#[cfg(test)]
use screen::SCREEN_BAND_BYTES;
pub use screen::{SCREEN_H, SCREEN_W, Screen, screen_png};
use screen::SCREEN_EVERY;

/// USB IDs of Open Stomp's serial port: build 70+ keeps the pedal's own ID (stock has no serial port on it, so a serial
/// port there is Open Stomp); builds up to 69 used pid.codes' test ID.
const IDS: [(u16, u16); 2] = [(0x3962, 0x2000), (0x1209, 0x0001)];
/// How often the settings are read again (they can change on the pedal's own Settings page). Over Bluetooth less
/// often: the reply is ~2 KB, over a second of what the module delivers (~1.5 KB/s), with the worker waiting.
const SETTINGS_EVERY: Duration = Duration::from_secs(5);
const SETTINGS_EVERY_BLE: Duration = Duration::from_secs(30);
const SETTINGS_EVERY_SGEN: Duration = Duration::from_secs(600);
/// The effect list kept between runs (first line: its `fxlist` `sum=`, then the `fxinfo` lines).
const FX_CACHE: &str = "fx-modules.txt";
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
    /// The parameter that picks one: the Amp's model, the Cab's IR.
    fn picker(self) -> &'static str {
        match self {
            Kind::Nam => "amp_model",
            Kind::Ir => "cab_ir",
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

/// How to reach the pedal (Settings > Connection), kept in the config folder's `connect-via`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Via {
    /// USB when it's plugged in, else Bluetooth (as before this setting).
    #[default]
    Auto,
    Usb,
    Bluetooth,
}

impl Via {
    fn of(n: u8) -> Via {
        match n {
            1 => Via::Usb,
            2 => Via::Bluetooth,
            _ => Via::Auto,
        }
    }

    fn file(app: &AppHandle) -> Option<std::path::PathBuf> {
        app.path().app_config_dir().ok().map(|d| d.join("connect-via"))
    }

    /// The choice saved (Auto when none was, or it can't be read).
    pub fn saved(app: &AppHandle) -> Via {
        match Via::file(app).and_then(|f| std::fs::read_to_string(f).ok()).as_deref().map(str::trim) {
            Some("usb") => Via::Usb,
            Some("bluetooth") => Via::Bluetooth,
            _ => Via::Auto,
        }
    }

    pub fn save(self, app: &AppHandle) -> Result<(), String> {
        let f = Via::file(app).ok_or("no config folder")?;
        if let Some(d) = f.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        let word = match self {
            Via::Auto => "auto",
            Via::Usb => "usb",
            Via::Bluetooth => "bluetooth",
        };
        std::fs::write(&f, format!("{word}\n")).map_err(|e| e.to_string())
    }

    /// Whether a link over `t` is one this choice allows.
    fn allows(self, t: Transport) -> bool {
        match self {
            Via::Auto => true,
            Via::Usb => t == Transport::Usb,
            Via::Bluetooth => t == Transport::Bluetooth,
        }
    }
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
    /// As many as the pedal has (50 before v38, 100 from v38, then as many as are used, always over 100: build 199) once read; empty before. The USB upload's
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
    /// Firmware build 120 (`fsmap`): the loaded preset's Per Preset footswitches, left and right (None: not mapped).
    /// None: an older build.
    pub fs_map: Option<Vec<Option<proto::FsMapEntry>>>,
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
    /// Build 75: the `mods` reply: the effect modules loaded and how full their code space and memory are (asked for by
    /// Pedal Settings › Storage).
    pub mods: Option<String>,
    /// Shared storage: the `pool` reply, what each sector of it holds (asked for by Pedal Settings › Storage); None: older firmware.
    pub pool: Option<Pool>,
    pub console: Vec<ConsoleLine>,
    /// Build 171: the crashes and hangs saved on the pedal, the oldest first; None: older firmware, or not read.
    pub crashes: Option<Vec<crashes::Crash>>,
    /// Build 202: the pedal's update mode: "ok", "damaged" (its spare copy is good: [`Job::LoaderRepair`]), "spare" (only the spare is), "other"
    /// (a version it doesn't know). None: older firmware, or not read.
    pub loader: Option<String>,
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
    /// The user disconnected the pedal: it is left alone, for other programs, until they connect again.
    pub released: bool,
    /// Build 73: per NAM slot (as `nam_slots`), whether the model there has a fitted filter (the Amp's "Light" data,
    /// fw_light.rs) made for it; None
    /// for an empty slot or one that couldn't be read. Empty while unknown: an older build, or over Bluetooth.
    pub nam_light: Vec<Option<bool>>,
    /// Build 195 (slots, effects and shells in one storage): where each used slot is, as `nam_slots` / `ir_slots`; empty before it.
    pub nam_at: Vec<Option<SlotAt>>,
    pub ir_at: Vec<Option<SlotAt>>,
    /// Build 195: how much room there is (`room`).
    pub room: Option<Room>,
    /// What each saved preset plays (`PresetUses`, asked for by Storage › Manage); None: not read, or not possible (Bluetooth).
    pub preset_uses: Option<Vec<PresetUse>>,
    /// How long making the last Light data took here (seconds), once one was made this session.
    pub light_secs: Option<u32>,
    /// Build 77: the effect modules on the pedal (`fxlist`, `fxinfo`), factory, installed and hidden ones; None: not
    /// read yet, or firmware without modules (its blocks' types are the fixed lists).
    pub modules: Option<Vec<fw_fx::Module>>,
    /// The module store's room (`fxlist`).
    pub fx_store: Option<fw_fx::Store>,
    /// UI shells (`shlist`, `shinfo`, `shget`): the ones on the pedal, the chosen one and its settings' values. None: not
    /// read yet, or firmware without shells (its New Interface is in the settings).
    pub shells: Option<fw_shell::Shells>,
    /// Build 140: the loop's waveform (`loop wave`: 240 peaks, 0-255), fetched when the status line's `loop_wave=`
    /// changes; empty with no loop or older firmware.
    pub loop_wave: Vec<u8>,
    /// Doom runs on the pedal (fw/doom.rs): it answers nothing else until it restarts.
    pub doom: bool,
}

impl FwState {
    /// The NAM or the IR slots' names.
    fn slots_mut(&mut self, kind: Kind) -> &mut Vec<Option<String>> {
        match kind {
            Kind::Nam => &mut self.nam_slots,
            Kind::Ir => &mut self.ir_slots,
        }
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub text: String,
    pub error: bool,
    /// It was refused, or a part of it, because the pedal's storage is full.
    pub no_room: Option<NoRoom>,
}

/// What didn't fit. `n`: another number each time.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct NoRoom {
    pub n: u32,
    /// "effect", "shell", "nam", "ir", "filter", or "files" (several: `bytes` is all of them).
    pub what: &'static str,
    pub name: String,
    pub bytes: u32,
}

/// Something in the storage, to delete: an effect's or shell's number, or a slot (0-based).
#[derive(Clone, Debug, PartialEq, Serialize, serde::Deserialize)]
pub struct StoredRef {
    pub what: StoredWhat,
    pub num: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StoredWhat {
    Nam,
    Ir,
    Effect,
    Shell,
}

/// A slot (0-based) and the name it gets.
#[derive(Clone, Debug, PartialEq, Serialize, serde::Deserialize)]
pub struct SlotName {
    pub slot: u16,
    pub name: String,
}

/// What a saved preset plays: its slots (0-based) and installed effects.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PresetUse {
    pub preset: usize,
    pub nam: Vec<u32>,
    pub ir: Vec<u32>,
    pub effects: Vec<u32>,
}

impl Message {
    /// A job's outcome: Ok is news, Err an error.
    fn of(r: Result<String, String>) -> Message {
        match r {
            Ok(text) => Message { text, error: false, no_room: None },
            Err(text) => Message { text, error: true, no_room: None },
        }
    }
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
    Import { kind: Kind, slot: Option<u16>, path: String, name: Option<String> },
    /// Packs (zips, folders, files) into the next empty slots, named "Model | Variant" and skipping names
    /// already saved, as `oslink.py import` (fw_pack.rs).
    BulkImport {
        paths: Vec<String>,
        /// New model names for the packs (the preview's), by pack.
        #[serde(default)]
        renames: fw_pack::Renames,
    },
    /// What BulkImport would do with `paths` (into `pack_preview`), without converting or sending anything.
    PreviewPacks {
        paths: Vec<String>,
        #[serde(default)]
        renames: fw_pack::Renames,
    },
    ClosePreview,
    Delete { kind: Kind, slot: u16 },
    /// Build 139: several slots' names at once (a model's, with all its variants).
    RenameSlots { kind: Kind, items: Vec<SlotName> },
    /// Several things of the storage at once (Storage › Manage).
    DeleteStored { items: Vec<StoredRef> },
    /// What the saved presets play (`flashread`: USB).
    PresetUses,
    /// Build 139: rename a NAM / IR slot in place (`slotname`): the model and its fitted filter stay.
    RenameSlot { kind: Kind, slot: u16, name: String },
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
    /// Build 138: a new preset in an empty one, as pressing it on the pedal: every value at its default, a free chain
    /// with no blocks or the fixed chain; it is then in use (`preset_new N free|fixed`).
    NewPreset { preset: u8, free: bool },
    RenamePreset { preset: u8, name: String },
    DeletePreset { preset: u8 },
    /// Edit the Custom theme (the pedal copies the theme in use first).
    ThemeColor { role: String, color: String },
    ThemeCopy,
    /// Build 178: what follows "Open Stomp" in its Bluetooth name (empty: nothing). The pedal restarts its Bluetooth.
    BtName { name: String },
    /// One of the current preset's scenes (v42; 0-based: `scene 1..4`).
    Scene { scene: u8 },
    /// The looper (v45): `loop a|b|undo|clear` (build 140: `redo`, `half on|off`, `rev on|off`).
    Loop { action: String },
    /// Build 140, USB: save the loop as it plays to `path` (a 48 kHz mono WAV).
    LoopSave { path: String },
    /// Build 140, USB: a WAV file becomes the loop (stopped), replacing what the looper holds.
    LoopLoad { path: String },
    /// Build 189, USB: Doom with the game's data from `path` (a WAD); it ends with a restart of the pedal.
    Doom { path: String },
    DoomStop,
    /// The drum machine (v51): `drums on|off` (Settings > Drums > Drums).
    Drums { on: bool },
    /// The tuner (v39): `tuner on|off`.
    Tuner { on: bool },
    /// The MIDI CC maps (v55): `cc <line>`, line = set / del / clear / learn ... (fw_proto::cc_command_ok).
    Cc { line: String },
    /// Build 120: the loaded preset's Per Preset footswitches: `fsmap set l|r <key> <1st> <2nd>` / `fsmap clear l|r`.
    FsMap { line: String },
    /// Settings > Buttons (v56): `btn learn <action>|off`, `btn reset` (the sets themselves are settings: Set).
    Btn { line: String },
    /// Firmware #98 (build 163): Amp `amp`'s Normalize (its model's level, kept per model): `normalize <amp>
    /// learn|stop|<dB>`. The status line shows it (`nz=`, `nz_learn=`).
    Normalize { amp: u8, action: String },
    /// The pedal's knob and buttons (`ui cw|ccw|press|back|hold|sys|savebtn|geqbtn|fsl|fsr|fsboth|fshold [n]`).
    Ui { action: String, count: Option<u8> },
    Perf,
    /// `mods`: how full the effects' code space and memory are.
    Mods,
    /// `pool`: what each sector of the effects' and shells' storage holds.
    Pool,
    Bench { steps: u8 },
    Console { line: String },
    /// Build 171: read the saved crashes again; delete them all.
    Crashes,
    CrashesClear,
    /// Build 202, USB: put update mode's spare copy in its place. The pedal refuses unless it is damaged and the spare is good.
    LoaderRepair,
    ClearMessage,
    /// The app is quitting: let go of the pedal (over Bluetooth: disconnect, so BlueZ isn't left holding it), then
    /// say so. Not from the frontend.
    #[serde(skip)]
    Shutdown(mpsc::Sender<()>),
    /// Settings > Connection changed ([`Fw::set_via`]): a link the new choice doesn't allow is let go of. Not from
    /// the frontend.
    #[serde(skip)]
    ViaChanged,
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
    MakeLight { slot: u16 },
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
    /// Install a UI shell (.osshell) from `path` (`shput`), replacing one with the same id.
    ShellInstall { path: String },
    /// Install one of the shells the Manager comes with (fw_shell.rs `INCLUDED`), by its id.
    ShellAdd { id: String },
    /// Put back the shell that comes with the firmware (`shrestore <num>`).
    ShellRestore { num: u32 },
    /// Remove a shell (`shdel <num>`).
    ShellDelete { num: u32 },
    /// Choose the shell that draws the screens (`shsel <num>`; 0: Original).
    ShellUse { num: u32 },
    /// A shell's setting (`shset <num> <key> <value>`).
    ShellSet { num: u32, key: String, value: i32 },
}

impl Job {
    /// Short, and without a list to read or anything a read under way depends on: may run between its commands.
    fn quick(&self) -> bool {
        matches!(
            self,
            Job::Set { .. }
                | Job::Chain { .. }
                | Job::ChainAction { .. }
                | Job::LoadPreset { .. }
                | Job::Scene { .. }
                | Job::Loop { .. }
                | Job::Drums { .. }
                | Job::Tuner { .. }
                | Job::Normalize { .. }
                | Job::Ui { .. }
                | Job::ShellSet { .. }
                | Job::ClearMessage
        )
    }

    /// Jobs that a later one of the same kind makes pointless (a knob sweep, a colour being dragged).
    fn supersedes(&self, earlier: &Job) -> bool {
        match (self, earlier) {
            (Job::Set { key: a, .. }, Job::Set { key: b, .. }) => a == b,
            (Job::ThemeColor { role: a, .. }, Job::ThemeColor { role: b, .. }) => a == b,
            (Job::ShellSet { num: n, key: a, .. }, Job::ShellSet { num: m, key: b, .. }) => n == m && a == b,
            // a Normalize sweep: only the last value (not learn / stop)
            (Job::Normalize { amp: a, action: x }, Job::Normalize { amp: b, action: y }) => {
                a == b && proto::valid_number(x) && proto::valid_number(y)
            }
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
    /// The mirrored screen changed (its new number): the frontend fetches it with `fw_screen`.
    Screen(u64),
}

struct Shared {
    state: Mutex<FwState>,
    status: Mutex<FwStatus>,
    cancel: AtomicBool,
    /// Where data backups go (Documents/Open Stomp/Data).
    data_dir: Mutex<Option<std::path::PathBuf>>,
    /// The app's cache folder: the effect list kept between runs (#84).
    cache_dir: Mutex<Option<std::path::PathBuf>>,
    /// The screen view is open: mirror the pedal's screen.
    screen_on: AtomicBool,
    screen: Mutex<Screen>,
    /// [`Via`] as a number (0 Auto, 1 USB, 2 Bluetooth): read by the opener.
    via: AtomicU8,
    /// Disconnected by the user ([`Fw::set_released`]).
    released: AtomicBool,
}

impl Shared {
    fn new() -> Arc<Shared> {
        Arc::new(Shared {
            state: Mutex::new(FwState::default()),
            status: Mutex::new(FwStatus::default()),
            cancel: AtomicBool::new(false),
            data_dir: Mutex::new(None),
            cache_dir: Mutex::new(None),
            screen_on: AtomicBool::new(false),
            screen: Mutex::new(Screen { frame: vec![0; SCREEN_W * SCREEN_H * 2], seq: 0 }),
            via: AtomicU8::new(0),
            released: AtomicBool::new(false),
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
        shared.via.store(Via::saved(&app) as u8, Ordering::SeqCst);
        let sink = Box::new(move |e: Event| {
            let _ = match e {
                Event::State(s) => app.emit("fw", s),
                Event::Status(s) => app.emit("fw-status", s),
                Event::Screen(seq) => app.emit("fw-screen", seq),
            };
        });
        // Bluetooth starts (and scans, beside the hub's own link for stock pedals) the first time no USB pedal is found
        let mut ble: Option<fw_ble::Central> = None;
        let via = shared.clone();
        let open: Opener = Box::new(move || {
            let v = Via::of(via.via.load(Ordering::SeqCst));
            if v != Via::Bluetooth
                && let Some(path) = find_port()
            {
                let port = open_usb(&path);
                return Some((path, port));
            }
            if v == Via::Usb {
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

    /// How to reach the pedal: a link over the other way is let go of, and the next try uses this.
    pub fn set_via(&self, via: Via) {
        self.shared.via.store(via as u8, Ordering::SeqCst);
        self.send(Job::ViaChanged);
    }

    /// Let go of the pedal (true) after the job running now, or in the middle of reading its lists, and leave it alone; or look
    /// for it again. Not kept: the next start connects by itself.
    pub fn set_released(&self, on: bool) {
        self.shared.released.store(on, Ordering::SeqCst);
        self.send(Job::ViaChanged); // (wakes the thread)
    }

    pub fn via(&self) -> Via {
        Via::of(self.shared.via.load(Ordering::SeqCst))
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

    /// The app's cache folder (set once at startup).
    pub fn set_cache_dir(&self, dir: std::path::PathBuf) {
        *self.shared.cache_dir.lock().unwrap() = Some(dir);
    }

    pub fn data_store(&self) -> Result<DataStore, String> {
        self.shared.data_dir.lock().unwrap().clone().map(|dir| DataStore { dir }).ok_or_else(|| "No folder for data backups.".into())
    }

    /// A job that answers (`reply`), waited for up to `wait`: for the commands that need the pedal's answer at once.
    fn ask<T>(&self, job: impl FnOnce(mpsc::Sender<Result<T, String>>) -> Job, wait: Duration) -> Result<T, String> {
        let (tx, rx) = mpsc::channel();
        self.send(job(tx));
        rx.recv_timeout(wait).map_err(|_| "No pedal with the Open Stomp firmware is connected.".to_owned())?
    }

    /// The CRC-32 of each region (name, offset, length) as the pedal computes it (`flashcrc`, build 66 on).
    pub fn flash_crcs(&self, regions: Vec<(String, u32, u32)>) -> Result<Vec<(String, u32)>, String> {
        self.ask(|reply| Job::FlashCrc { regions, reply }, Duration::from_secs(10))
    }

    /// What importing a preset export would do on the pedal connected now (it reads the pedal's slot headers).
    pub fn preset_plan(&self, path: String, mode: ImportMode) -> Result<ImportPlan, String> {
        self.ask(|reply| Job::PresetPlan { path, mode, reply }, Duration::from_secs(60))
    }

    /// The effect modules on the pedal and the store's room (`fxlist`), as last read.
    pub fn modules(&self) -> (Option<Vec<fw_fx::Module>>, Option<fw_fx::Store>) {
        let s = self.shared.state.lock().unwrap();
        (s.modules.clone(), s.fx_store.clone())
    }

    /// What the connected pedal runs, for checking a shell's file (fw_shell::inspect).
    pub fn shell_target(&self) -> fw_shell::Target {
        shells::target(&self.shared.state.lock().unwrap())
    }

    pub fn snapshot(&self) -> FwSnapshot {
        FwSnapshot { state: self.shared.state.lock().unwrap().clone(), status: self.shared.status.lock().unwrap().clone() }
    }
}

type Outcome = Option<Result<String, String>>;

/// A slot's image in the flash (`slotat`): where it starts (its 72-byte header), its bytes, and its fitted filter's (0, 0: none).
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SlotAt {
    pub at: u32,
    pub bytes: u32,
    pub light_at: u32,
    pub light_bytes: u32,
}

/// `slotat nam 1=<offset>,<bytes>,<light offset>,<light bytes> 4=...` into `count` entries.
fn parse_slotat(line: &str, kind: &str, count: usize) -> Option<Vec<Option<SlotAt>>> {
    let rest = line.strip_prefix("slotat ")?.strip_prefix(kind)?;
    let mut out = vec![None; count];
    for w in rest.split_whitespace() {
        let (n, v) = w.split_once('=')?;
        let v: Vec<u32> = v.split(',').map(str::parse).collect::<Result<_, _>>().ok()?;
        let [at, bytes, light_at, light_bytes] = v[..] else { return None };
        if at as u64 + bytes as u64 > 0x100_0000 || light_at as u64 + light_bytes as u64 > 0x100_0000 {
            return None;
        }
        *out.get_mut(n.parse::<usize>().ok()?.checked_sub(1)?)? = Some(SlotAt { at, bytes, light_at, light_bytes });
    }
    Some(out)
}

/// `room free=<bytes> fx=<n> shell=<n> nam=<n> ir=<n>`: free in all, and the largest file of each kind that fits now.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Room {
    pub free: u32,
    pub fx: u32,
    pub shell: u32,
    pub nam: u32,
    pub ir: u32,
}

fn parse_room(line: &str) -> Option<Room> {
    let f = fw_fx::fields(line, "room")?;
    let n = |k: &str| f.iter().find(|(n, _)| n == k).and_then(|(_, v)| v.parse().ok());
    Some(Room { free: n("free")?, fx: n("fx")?, shell: n("shell")?, nam: n("nam")?, ir: n("ir")? })
}

/// `pool`: from `base` in the flash, one character for each `step` bytes: `.` free, `e` an effect, `s` a shell, `r` kept for lists;
/// build 195: `n` a NAM model, `i` an IR, `l` a fitted filter, `x` something else's.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Pool {
    pub base: u32,
    pub step: u32,
    pub map: String,
}

fn parse_pool(line: &str) -> Option<Pool> {
    let f = fw_fx::fields(line, "pool")?;
    let get = |k: &str| f.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
    let p = Pool { base: get("base")?.parse().ok()?, step: get("step")?.parse().ok()?, map: get("map")?.to_string() };
    let end = p.base as u64 + p.step as u64 * p.map.len() as u64;
    (p.step >= 256 && !p.map.is_empty() && end <= 0x100_0000 && p.map.bytes().all(|b| b".esrnilx".contains(&b))).then_some(p)
}
/// The first build that takes an effect module over Bluetooth.
const MODULE_BLE_BUILD: u32 = 191;

/// The effect list as read from the pedal: `fxlist`'s `sum=`, `fxsums`' checksums (build 191; else none) and the
/// `fxinfo` lines.
#[derive(Default)]
struct FxCache {
    sum: String,
    sums: Vec<String>,
    lines: Vec<String>,
}

impl FxCache {
    /// On disk: the sum, the checksums (`fxsums ...`, when there are any), then the lines.
    fn parse(text: &str) -> FxCache {
        let mut it = text.lines().peekable();
        let sum = it.next().unwrap_or_default().to_string();
        let sums = it.next_if(|l| l.starts_with("fxsums ")).map_or_else(Vec::new, |l| l.split_whitespace().skip(1).map(str::to_string).collect());
        FxCache { sum, sums, lines: it.map(str::to_string).collect() }
    }

    fn text(&self) -> String {
        let sums = if self.sums.is_empty() { String::new() } else { format!("fxsums {}\n", self.sums.join(" ")) };
        format!("{}\n{sums}{}\n", self.sum, self.lines.join("\n"))
    }

    /// The `fxinfo` line kept for this checksum, as entry `i`.
    fn line_for(&self, sum: &str, i: usize) -> Option<String> {
        let line = self.lines.get(self.sums.iter().position(|s| s == sum)?)?;
        let (_, rest) = line.strip_prefix("fxinfo i=")?.split_once(' ')?;
        Some(format!("fxinfo i={i} {rest}"))
    }
}

struct Worker {
    sink: Box<dyn Fn(Event) + Send>,
    open: Opener,
    shared: Arc<Shared>,
    link: Option<Link>,
    /// Where the jobs come from (None in most tests), and those taken from it but not yet run: see [`Worker::between`].
    jobs: Option<Receiver<Job>>,
    waiting: Vec<Job>,
    seq: u64,
    /// (preset, edited) of the last status line, to notice saves made on the pedal.
    last_preset: Option<(String, bool)>,
    /// Build 131 (#84): the status line's `pgen=` / `sgen=`, counting the pedal's preset-list and settings changes:
    /// with them, the presets and settings are read again only when they change (not on a guess).
    last_pgen: Option<String>,
    last_sgen: Option<String>,
    /// Build 131: the effect list last read, with its `fxlist` `sum=` (also kept on disk between runs).
    fx_cache: Option<FxCache>,
    /// The shell list last read: its `shlist` `sum=`, and when it was last looked at.
    shell_sum: Option<String>,
    shells_at: Instant,
    /// Said once the pedal is back: what the lost connection cut short.
    cut_short: Option<String>,
    /// What the job running now had no room for, and how many such there were.
    short: Option<NoRoom>,
    shorts: u32,
    last_theme: Option<String>,
    /// The status line's `cc=` (entries in the maps): when it changes, the maps are read again.
    last_cc: Option<String>,
    cc_due: bool,
    /// The status line's `fsm=` (build 120): when it changes, the Per Preset footswitches are read again.
    last_fsm: Option<String>,
    fsm_due: bool,
    /// The status line's `btn_learn=` (v56): when the pedal stops listening, the settings are read again.
    last_btn: Option<String>,
    /// Build 140: the status line's `loop_wave=` whose waveform we have, and when it was last fetched.
    last_wave: Option<String>,
    wave_at: Instant,
    settings_at: Instant,
    settings_due: Option<Instant>,
    presets_due: bool,
    slots_due: bool,
    /// A port that couldn't be opened, so the message isn't repeated every second.
    failed: Option<String>,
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
            jobs: None,
            waiting: Vec::new(),
            seq: 0,
            last_preset: None,
            last_pgen: None,
            last_sgen: None,
            fx_cache: None,
            shell_sum: None,
            shells_at: Instant::now(),
            cut_short: None,
            short: None,
            shorts: 0,
            last_theme: None,
            last_cc: None,
            cc_due: false,
            last_fsm: None,
            fsm_due: false,
            last_btn: None,
            last_wave: None,
            wave_at: Instant::now(),
            settings_at: Instant::now(),
            settings_due: None,
            presets_due: false,
            slots_due: false,
            failed: None,
            screen_sums: Vec::new(),
            screen_at: Instant::now(),
            screen_ok: None,
            light_seen: Vec::new(),
            light_opts: fw_light::Options::default(),
        }
    }

    fn run(mut self, rx: Receiver<Job>) {
        self.jobs = Some(rx);
        loop {
            if !self.leave() && self.link.is_none() {
                self.connect();
            }
            let wait = if self.link.is_some() { 40 } else { 1000 };
            let first = match (&self.jobs, self.waiting.is_empty()) {
                (Some(rx), true) => rx.recv_timeout(Duration::from_millis(wait)).map(Some),
                _ => Ok(None),
            };
            match first {
                Ok(job) => {
                    self.waiting.extend(job);
                    self.take_jobs();
                    let mut batch = std::mem::take(&mut self.waiting);
                    if let Some(Job::Shutdown(done)) = batch.iter().position(|j| matches!(j, Job::Shutdown(_))).map(|i| batch.swap_remove(i)) {
                        self.link = None;
                        // (the opener holds the Bluetooth link: dropping it disconnects and stops its thread)
                        self.open = Box::new(|| None);
                        let _ = done.send(());
                        return;
                    }
                    if batch.iter().any(|j| matches!(j, Job::ViaChanged)) {
                        batch.retain(|j| !matches!(j, Job::ViaChanged));
                        let via = Via::of(self.shared.via.load(Ordering::SeqCst));
                        if self.link.is_some() && self.state().transport.is_some_and(|t| !via.allows(t)) {
                            self.lost(); // (dropping the link disconnects Bluetooth; the next pass connects the new way)
                        }
                    }
                    self.batch(batch);
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            self.poll(Duration::from_millis(15));
        }
    }

    /// The user's Disconnect: true while the pedal is left alone.
    fn leave(&mut self) -> bool {
        let on = self.shared.released.load(Ordering::SeqCst);
        if on && self.link.is_some() {
            self.lost();
        }
        if self.state().released != on {
            self.set(|s| {
                s.released = on;
                s.usb_denied &= !on;
                s.usb_busy &= !on;
            });
            self.failed = None;
            self.emit();
        }
        on
    }

    fn take_jobs(&mut self) {
        if let Some(rx) = &self.jobs {
            self.waiting.extend(rx.try_iter());
        }
    }

    /// Between the reads of a long one: the quick jobs that came meanwhile, in their order, up to the first that isn't.
    /// Reading everything on connecting takes up to a minute over Bluetooth, and a knob turned then only reached the
    /// pedal at the end.
    fn between(&mut self) -> Io<()> {
        self.take_jobs();
        let n = self.waiting.iter().position(|j| !j.quick()).unwrap_or(self.waiting.len());
        if n > 0 {
            let now = self.waiting.drain(..n).collect();
            self.batch(now);
        }
        if self.shared.released.load(Ordering::SeqCst) {
            self.link = None; // (Disconnect doesn't wait for the rest of the lists)
        }
        if self.link.is_none() {
            return Err(std::io::Error::new(ErrorKind::NotConnected, "not connected"));
        }
        Ok(())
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
        let (Ok(text) | Err(text)) = &r;
        fw_log::push(Entry { host: true, ..Entry::new(if r.is_ok() { Topic::System } else { Topic::Problems }, "Manager", text.clone()) });
        self.set(|s| s.message = Some(Message::of(r)));
    }

    fn connect(&mut self) {
        let Some((path, port)) = (self.open)() else {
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
                self.last_pgen = None;
                self.last_sgen = None;
                self.last_theme = None;
                self.screen_sums.clear();
                self.screen_ok = None;
                self.set(|s| {
                    *s = FwState { connected: true, port: Some(path), transport: Some(transport), ..FwState::default() };
                });
                self.emit();
                let on = self.state().port.clone().unwrap_or_default();
                fw_log::push(Entry::new(Topic::System, "Connected", on));
                self.run_job(Job::Refresh);
                if self.link.is_some() && self.hello().is_err() {
                    self.lost();
                }
                if self.link.is_some()
                    && let Some(text) = self.cut_short.take()
                {
                    self.message(Err(text));
                    self.emit();
                }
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
        if self.link.take().is_some() {
            fw_log::push(Entry::new(Topic::System, "Disconnected", ""));
        }
        self.set(|s| *s = FwState::default());
        *self.shared.status.lock().unwrap() = FwStatus::default();
        self.emit();
        (self.sink)(Event::Status(FwStatus::default()));
    }

    /// Connected over Bluetooth: slow, and no screen or data jobs.
    fn bluetooth(&self) -> bool {
        self.link.as_ref().is_some_and(|l| l.slow)
    }

    fn with_link<T>(&mut self, f: impl FnOnce(&mut Link) -> Io<T>) -> Io<T> {
        let r = f(self.link.as_mut().ok_or_else(|| std::io::Error::new(ErrorKind::NotConnected, "not connected"))?);
        // #84: a status line that came meanwhile goes on at once: over Bluetooth the reads on connecting take a while,
        // and the pages waited for them ("Waiting for the pedal's status")
        self.pass_status();
        r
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
        if self.state().doom {
            return;
        }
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
        let pgen = fields.get("pgen").cloned();
        if pgen.is_some() {
            // build 131: the pedal counts its preset-list changes
            if self.last_pgen.is_some() && pgen != self.last_pgen {
                self.presets_due = true;
            }
        } else if let Some((p, e)) = &self.last_preset {
            let n: usize = preset.parse().unwrap_or(0);
            let unknown = n >= 1 && self.state().presets.get(n - 1).is_some_and(|x| x.is_none());
            if (*p != preset && (*e || unknown)) || (*p == preset && *e && !edited) {
                self.presets_due = true;
            }
        }
        self.last_pgen = pgen;
        self.last_preset = Some((preset, edited));
        let sgen = fields.get("sgen").cloned();
        if self.last_sgen.is_some() && sgen.is_some() && sgen != self.last_sgen {
            self.settings_due = Some(Instant::now());
        }
        self.last_sgen = sgen;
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
        let fsm = fields.get("fsm").cloned();
        if fsm.is_some() && fsm != self.last_fsm {
            self.fsm_due = self.last_fsm.is_some();
        }
        self.last_fsm = fsm;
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
        self.loop_wave_due()?;
        if self.cc_due {
            self.cc_due = false;
            self.read_cc(false)?;
        }
        if self.fsm_due {
            self.fsm_due = false;
            self.read_fsmap()?;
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
        // (build 131: with sgen= the pedal tells when they change; the timed read is then only a safety net)
        let every = if self.last_sgen.is_some() {
            SETTINGS_EVERY_SGEN
        } else if self.bluetooth() {
            SETTINGS_EVERY_BLE
        } else {
            SETTINGS_EVERY
        };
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
        changed |= self.shells_due()?;
        if changed {
            self.emit();
        }
        Ok(())
    }

    fn read_slots(&mut self) -> Io<()> {
        let nam = self.numbered("slots", None)?;
        self.between()?;
        let ir = self.numbered("slots ir", None)?;
        match (nam, ir) {
            (Ok(n), Ok(i)) => self.set(|s| {
                s.nam_slots = n;
                s.ir_slots = i;
            }),
            (Err(e), _) | (_, Err(e)) => self.message(Err(format!("Couldn't read the slots: {e}"))),
        }
        self.read_places()?;
        self.read_light()
    }

    /// Build 195: the slots share one storage with the effects and shells, and can be anywhere in it.
    fn one_storage(&self) -> bool {
        self.build() >= fw_data::POOL_BUILD
    }

    /// Build 195: where the slots are (again after every install: the pedal may move things to make room), and the room left.
    pub(super) fn read_places(&mut self) -> Io<()> {
        if !self.one_storage() {
            return Ok(());
        }
        for (kind, arg) in [(Kind::Nam, "nam"), (Kind::Ir, "ir")] {
            let count = self.slots_of(kind).len();
            let mut got = None;
            for _ in 0..READ_TRIES {
                got = self.with_link(|l| l.line(&format!("slotat {arg}"), |x| parse_slotat(x, arg, count)))?;
                if got.is_some() {
                    break;
                }
            }
            let got = got.unwrap_or_default();
            self.set(|s| match kind {
                Kind::Nam => s.nam_at = got,
                Kind::Ir => s.ir_at = got,
            });
        }
        self.read_room()
    }

    fn read_room(&mut self) -> Io<()> {
        if self.one_storage() {
            let room = self.with_link(|l| l.line("room", parse_room))?;
            self.set(|s| s.room = room);
        }
        Ok(())
    }

    /// Where slot `i`'s image is in the flash: its fixed place, or (build 195) what the pedal says. None: empty, or not known.
    pub(super) fn slot_at(&self, kind: Kind, i: usize) -> Option<u32> {
        if !self.one_storage() {
            return Some(fw_presets::slot_offset(kind, i));
        }
        let s = self.state();
        let list = if kind == Kind::Nam { &s.nam_at } else { &s.ir_at };
        list.get(i).copied().flatten().map(|p| p.at)
    }

    /// Why a slot image of `size` bytes can't be saved now (build 195; before it a slot always has room).
    fn slot_no_room(&self, kind: Kind, size: usize) -> Option<String> {
        let room = self.state().room?;
        fw_fx::no_room(Some(if kind == Kind::Nam { room.nam } else { room.ir }), size as u32, if kind == Kind::Nam { "model" } else { "IR" }, true)
    }

    /// A list, asked for again when its reply doesn't come whole: read once only, one lost over Bluetooth left the page
    /// at "Reading the presets…".
    fn numbered(&mut self, text: &str, count: Option<usize>) -> Io<Result<Vec<Option<String>>, String>> {
        let mut r = self.with_link(|l| l.numbered(text, count))?;
        for _ in 1..READ_TRIES {
            if r.is_ok() {
                break;
            }
            r = self.with_link(|l| l.numbered(text, count))?;
        }
        Ok(r)
    }

    fn read_presets(&mut self) -> Io<()> {
        match self.numbered("presets", Some(PRESETS))? {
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
        // (build 120: "cc list ch" adds the channels; older builds list them as "cc" does; build 124: "pd" adds the
        // pedals' ids above 129, which older builds ignore)
        let map = self.with_link(|l| l.line("cc list ch pd", proto::parse_cc_list))?;
        self.set(|s| s.cc_map = map.clone().unwrap_or_default());
        if targets {
            let t = if map.is_some() { self.with_link(|l| l.line("cc targets", proto::parse_cc_targets))? } else { None };
            self.set(|s| s.cc_targets = t.unwrap_or_default());
        }
        Ok(())
    }

    /// The Per Preset footswitches (build 120); older firmware: None.
    fn read_fsmap(&mut self) -> Io<()> {
        let m = self.with_link(|l| l.line("fsmap", proto::parse_fsmap))?;
        self.set(|s| s.fs_map = m);
        Ok(())
    }

    fn fsmap(&mut self, line: &str) -> Io<Outcome> {
        if !proto::fsmap_command_ok(line) {
            return Ok(Some(Err(format!("Not a footswitch mapping command: {line}"))));
        }
        let r = self.with_link(|l| l.ask(&format!("fsmap {line}"), Duration::from_secs(2)))?;
        self.read_fsmap()?;
        Ok(match r {
            Ok(_) => None,
            Err(e) => Some(Err(format!("The pedal didn't take it: {e}"))),
        })
    }

    fn btn(&mut self, line: &str) -> Io<Outcome> {
        if !proto::btn_command_ok(line) {
            return Ok(Some(Err(format!("Not a buttons command: {line}"))));
        }
        let r = self.with_link(|l| l.ask(&format!("btn {line}"), Duration::from_secs(2)))?;
        self.settings_due = Some(Instant::now());
        Ok(r.err().map(|e| Err(format!("The pedal didn't take it: {e}"))))
    }

    fn normalize(&mut self, amp: u8, action: &str) -> Io<Outcome> {
        if !(amp == 1 || amp == 2) || !(action == "learn" || action == "stop" || proto::valid_number(action)) {
            return Ok(Some(Err(format!("Not a Normalize command: {amp} {action}"))));
        }
        let r = self.with_link(|l| l.ask(&format!("normalize {amp} {action}"), Duration::from_secs(2)))?;
        Ok(r.err().map(|e| Err(format!("Normalize: {e}"))))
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
            if self.doom_seen(&version) {
                return Ok(());
            }
            self.set(|s| s.version = version.ok().map(|v| v.trim_start_matches("ok version").trim().to_string()));
        }
        // (each list is shown as it comes: over Bluetooth all of it takes a while, the modules ~30 s the first time)
        self.between()?;
        self.read_presets()?;
        self.emit();
        self.between()?;
        self.read_slots()?;
        self.emit();
        if everything {
            // (before the settings: with them the page knows whether the New Interface's are there or a list of shells)
            self.between()?;
            self.read_shells()?;
        }
        self.between()?;
        self.read_settings()?;
        self.emit();
        self.between()?;
        let themes = self.with_link(|l| l.line("themes", proto::parse_themes))?;
        self.set(|s| s.themes = themes.unwrap_or_default());
        self.read_cc(true)?;
        self.between()?;
        self.read_fsmap()?;
        self.read_theme_colors()?;
        if everything {
            self.emit();
            self.between()?;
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
        let mut sum = None;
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
                        sum = l.split_whitespace().find_map(|kv| kv.strip_prefix("sum=")).map(str::to_string);
                        break;
                    }
                }
                None => {}
            }
        }
        let Some(store) = store else { return Ok(()) };
        let count = store.count.min(512);
        // build 131 (#84): the list read before, when its sum is the same (75 entries take ~30 s over Bluetooth)
        if let Some(sum) = &sum
            && let Some(list) = self.cached_modules(sum, count)
        {
            self.set(|s| {
                s.modules = Some(list);
                s.fx_store = Some(store);
            });
            return Ok(());
        }
        // build 191: a checksum for each effect: only the ones that changed since the list kept are read
        let mut sums = Vec::new();
        if self.build() >= MODULE_BLE_BUILD {
            sums = self.with_link(|l| l.line("fxsums", |x| x.strip_prefix("fxsums ").map(|t| t.split_whitespace().map(str::to_string).collect::<Vec<_>>())))?.unwrap_or_default();
            if sums.len() != count {
                sums.clear();
            }
        }
        let mut list = Vec::with_capacity(count);
        let mut lines = Vec::with_capacity(count);
        for i in 0..count {
            if let Some(line) = sums.get(i).and_then(|s| self.fx_cache.as_ref()?.line_for(s, i))
                && let Some(m) = fw_fx::parse_fxinfo(&line)
            {
                list.push(m);
                lines.push(line);
                continue;
            }
            self.between()?;
            let mut m = None;
            for _ in 0..READ_TRIES {
                m = self.with_link(|l| l.line(&format!("fxinfo {i}"), |x| fw_fx::parse_fxinfo(x).map(|m| (m, x.to_string()))))?;
                if m.is_some() {
                    break;
                }
            }
            let Some((m, line)) = m else { return Ok(()) };
            list.push(m);
            lines.push(line);
        }
        if let Some(sum) = sum {
            self.keep_modules(FxCache { sum, sums, lines });
        }
        self.set(|s| {
            s.modules = Some(list);
            s.fx_store = Some(store);
        });
        Ok(())
    }

    /// The effect list kept for this `sum=` (in memory, else on disk), if it has `count` entries that all read. One kept
    /// for another `sum=` stays in memory: some of its entries may still hold (`fxsums`).
    fn cached_modules(&mut self, sum: &str, count: usize) -> Option<Vec<fw_fx::Module>> {
        if self.fx_cache.as_ref().is_none_or(|c| c.sum != sum) {
            let path = self.shared.cache_dir.lock().unwrap().clone().map(|d| d.join(FX_CACHE));
            let disk = path.and_then(|p| std::fs::read_to_string(p).ok()).map(|t| FxCache::parse(&t));
            if let Some(disk) = disk.filter(|d| d.sum == sum || self.fx_cache.is_none()) {
                self.fx_cache = Some(disk);
            }
        }
        let c = self.fx_cache.as_ref().filter(|c| c.sum == sum)?;
        let list: Vec<_> = c.lines.iter().filter_map(|l| fw_fx::parse_fxinfo(l)).collect();
        (list.len() == count && c.lines.len() == count).then_some(list)
    }

    fn keep_modules(&mut self, c: FxCache) {
        if let Some(dir) = self.shared.cache_dir.lock().unwrap().clone() {
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(dir.join(FX_CACHE), c.text());
        }
        self.fx_cache = Some(c);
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
        if self.bluetooth() && self.build() < MODULE_BLE_BUILD {
            return Ok(Some(Err(format!("Installing an effect module over Bluetooth needs firmware build {MODULE_BLE_BUILD} or later. Update the pedal, or use the USB cable."))));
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
        let big = self.state().fx_store.as_ref().and_then(|s| s.big);
        if let Some(why) = fw_fx::no_room(big, bytes.len() as u32, "effect", self.one_storage()) {
            self.no_room("effect", &info.name, bytes.len());
            return Ok(Some(Err(format!("{} can't be installed: {why}.", info.name))));
        }
        self.busy(format!("Installing {}{}", info.name, if self.bluetooth() { ". Over Bluetooth this can take a minute" } else { "" }));
        let mut r = self.with_link(|l| l.send_file("fxput", None, &bytes, ""))?;
        if self.bluetooth() && matches!(&r, Err(e) if e.ends_with("crc") || e.ends_with("timeout") || e.starts_with("no reply")) {
            // damaged or lost on the way: once more
            let waiting = matches!(&r, Err(e) if e.starts_with("no reply"));
            r = self.with_link(|l| {
                l.start_over(waiting)?;
                l.send_file("fxput", None, &bytes, "")
            })?;
        }
        if matches!(&r, Err(e) if e.ends_with("full")) && big.is_some() {
            self.no_room("effect", &info.name, bytes.len());
        }
        self.read_modules()?;
        self.room_for_shells()?;
        self.read_places()?;
        Ok(Some(match r {
            Ok(_) => Ok(format!("Installed {} (version {}). It's in the {} Type lists now.", info.name, info.version, kind_name(info.kind))),
            Err(e) => Err(format!("The pedal didn't install {}: {}", info.name, fw_fx::why(&e))),
        }))
    }

    fn fx_delete(&mut self, num: u32) -> Io<Outcome> {
        let m = self.module(num);
        let name = m.as_ref().map_or_else(|| format!("module {num}"), |m| m.name.clone());
        let factory = m.as_ref().is_some_and(|m| m.place == "factory");
        let r = self.with_link(|l| l.ask(&format!("fxdel {num}"), Duration::from_secs(5)))?;
        self.read_modules()?;
        self.room_for_shells()?;
        self.read_places()?;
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
        if sets.is_empty() || self.link.is_none() || self.state().doom {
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
            if l.behind {
                l.resync()?;
            }
            let text: String = ok.iter().map(|(k, v)| format!("{k} {v}\n")).collect();
            l.sent(&text);
            l.write(text.as_bytes())?;
            // the pedal takes one command per main-loop pass
            let mut n = 0;
            let wait = l.patience(Duration::from_millis(1500 + 40 * ok.len() as u64));
            let lines = l.read(wait, |line| {
                if proto::is_reply_end(line) {
                    n += 1;
                }
                n >= ok.len()
            })?;
            l.behind |= l.slow && n < ok.len();
            Ok(lines)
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
        if self.state().doom && !matches!(job, Job::ClearMessage | Job::Shutdown(_) | Job::DoomStop) {
            const WHY: &str = "Doom is running on the pedal. Stop it first.";
            match job {
                Job::PresetPlan { reply, .. } => drop(reply.send(Err(WHY.into()))),
                Job::FlashCrc { reply, .. } => drop(reply.send(Err(WHY.into()))),
                _ => {}
            }
            self.message(Err(WHY.into()));
            self.emit();
            return;
        }
        self.short = None;
        let r: Io<Outcome> = match job {
            Job::Refresh => self.refresh(true).map(|_| None),
            Job::Import { kind, slot, path, name } => self.import(kind, slot, &path, name.as_deref()),
            Job::BulkImport { paths, renames } => self.bulk(&paths, &renames),
            Job::PreviewPacks { paths, renames } => self.preview_packs(&paths, &renames),
            Job::ClosePreview => {
                self.set(|s| s.pack_preview = None);
                Ok(None)
            }
            Job::Delete { kind, slot } => self.delete(kind, slot),
            Job::RenameSlots { kind, items } => self.rename_slots(kind, &items),
            Job::DeleteStored { items } => self.delete_stored(&items),
            Job::PresetUses => self.preset_uses(),
            Job::RenameSlot { kind, slot, name } => self.rename_slot(kind, slot, &name),
            Job::Set { key, value } => {
                self.run_sets(vec![(key, value)]);
                Ok(None)
            }
            Job::Chain { order } => self.chain(&order),
            Job::ChainAction { action } => self.chain_action(&action),
            Job::LoadPreset { preset } => self.load_preset(preset),
            Job::SavePreset { preset, name } => self.save_preset(preset, &name),
            Job::NewPreset { preset, free } => self.new_preset(preset, free),
            Job::RenamePreset { preset, name } => self.rename_preset(preset, &name),
            Job::DeletePreset { preset } => self.delete_preset(preset),
            Job::ThemeColor { role, color } => self.theme_color(&role, &color),
            Job::BtName { name } => self.bt_name(name.trim()),
            Job::ThemeCopy => self.simple("theme_copy", "Copied the theme in use to Custom.").and_then(|o| {
                self.read_settings()?;
                self.read_theme_colors()?;
                Ok(o)
            }),
            Job::Scene { scene } => self.scene(scene),
            Job::Loop { action } => self.looper(&action),
            Job::LoopSave { path } => self.loop_save(&path),
            Job::LoopLoad { path } => self.loop_load(&path),
            Job::Doom { path } => self.doom(&path),
            Job::DoomStop => self.doom_stop(),
            Job::Drums { on } => self.drums(on),
            Job::Tuner { on } => self.tuner(on),
            Job::Cc { line } => self.cc(&line),
            Job::FsMap { line } => self.fsmap(&line),
            Job::Btn { line } => self.btn(&line),
            Job::Normalize { amp, action } => self.normalize(amp, &action),
            Job::Ui { action, count } => self.ui(&action, count),
            Job::Perf => self.perf(),
            Job::Mods => self.mods(),
            Job::Pool => self.pool(),
            Job::Bench { steps } => self.bench(steps),
            Job::Console { line } => self.console(&line),
            Job::Crashes => self.read_crashes().map(|_| None),
            Job::CrashesClear => self.clear_crashes(),
            Job::LoaderRepair => self.loader_repair(),
            Job::ClearMessage => {
                self.set(|s| s.message = None);
                Ok(None)
            }
            Job::Shutdown(_) | Job::ViaChanged => Ok(None), // (taken in `run`)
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
            Job::ShellInstall { path } => self.shell_install(&path),
            Job::ShellAdd { id } => self.shell_add(&id),
            Job::ShellRestore { num } => self.shell_restore(num),
            Job::ShellDelete { num } => self.shell_delete(num),
            Job::ShellUse { num } => self.shell_use(num),
            Job::ShellSet { num, key, value } => self.shell_set(num, &key, value),
        };
        let short = self.short.take();
        match r {
            Ok(msg) => self.set(|s| {
                s.busy = None;
                s.progress = None;
                s.cancellable = false;
                if let Some(m) = msg {
                    s.message = Some(Message { no_room: short, ..Message::of(m) });
                }
            }),
            Err(_) => {
                self.lost();
                self.message(Err(self.cut_short.clone().unwrap_or_else(|| "The pedal disconnected.".into())));
            }
        }
        self.emit();
        self.pass_status();
    }

    /// A long job's progress: what it is doing, `done` of `total`, and whether it offers Stop.
    fn show_progress(&mut self, text: String, done: usize, total: usize, cancellable: bool) {
        self.set(|s| {
            s.busy = Some(text);
            s.progress = Some([done, total]);
            s.cancellable = cancellable;
            s.message = None;
        });
        self.emit();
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

    /// The Amp's model or the Cab's IR in use, as the status line last said.
    fn picked_entry(&self, kind: Kind) -> Option<String> {
        self.link.as_ref().and_then(|l| l.status.get(kind.picker())).cloned()
    }

    /// Put back the model / IR in use before an import: the pedal selects what it's sent (`upload`) and what it saves
    /// (`save`), and an import shouldn't change the sound.
    fn keep_picked(&mut self, kind: Kind, before: Option<String>) {
        let Some(v) = before else { return };
        self.run_sets(vec![(kind.picker().to_string(), v.clone())]);
        self.override_status(&[(kind.picker().to_string(), v)]);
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

    fn tuner(&mut self, on: bool) -> Io<Outcome> {
        let cmd = if on { "tuner on" } else { "tuner off" };
        match self.with_link(|l| l.ask(cmd, Duration::from_secs(2)))? {
            Ok(_) => {
                self.override_status(&[("tuner".into(), if on { "1" } else { "0" }.into())]);
                Ok(None)
            }
            Err(e) => Ok(Some(Err(format!("The tuner didn't switch {}: {e}", if on { "on" } else { "off" })))),
        }
    }

    /// Preset `n` (1-based) is the one in use now, as saved: shown at once, before the next status line.
    fn on_preset(&mut self, n: usize) {
        self.override_status(&[("preset".into(), n.to_string()), ("edited".into(), "0".into())]);
        self.last_preset = Some((n.to_string(), false));
    }

    /// Preset `i`'s (0-based) name in the list; None: empty.
    fn preset_named(&self, i: usize, name: Option<String>) {
        self.set(|s| {
            if let Some(x) = s.presets.get_mut(i) {
                *x = name;
            }
        });
    }

    fn load_preset(&mut self, p: u8) -> Io<Outcome> {
        let n = p as usize + 1;
        if n > PRESETS {
            return Ok(Some(Err(format!("There are only {PRESETS} presets."))));
        }
        match self.with_link(|l| l.ask(&format!("preset {n}"), Duration::from_secs(3)))? {
            // (over Bluetooth the preset's values come a moment after its "ok", in the next status line, with preset=:
            // it is the current one from then, so the list's spinner shows until the sound is there, #84)
            Ok(_) if self.bluetooth() => Ok(None),
            Ok(_) => {
                self.on_preset(n);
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
                self.preset_named(p as usize, Some(saved.clone()));
                self.on_preset(n);
                Ok(Some(Ok(format!("Saved preset {n}: {saved}."))))
            }
            Err(e) => Ok(Some(Err(format!("Couldn't save preset {n}: {}", preset_error(&e))))),
        }
    }

    fn new_preset(&mut self, p: u8, free: bool) -> Io<Outcome> {
        let n = p as usize + 1;
        if n > PRESETS {
            return Ok(Some(Err(format!("There are only {PRESETS} presets."))));
        }
        let cmd = format!("preset_new {n} {}", if free { "free" } else { "fixed" });
        match self.with_link(|l| l.ask(&cmd, Duration::from_secs(5)))? {
            Ok(line) => {
                // "ok created N name"
                let name = line.splitn(4, ' ').nth(3).map_or_else(|| format!("Preset {n}"), str::to_string);
                self.preset_named(p as usize, Some(name.clone()));
                // (over Bluetooth its values come in the next status line, with preset=, as after a load)
                if !self.bluetooth() {
                    self.on_preset(n);
                }
                Ok(Some(Ok(format!("Made preset {n}: {name}{}.", if free { ", a free chain with no blocks yet" } else { "" }))))
            }
            Err(e) => Ok(Some(Err(format!("Couldn't make preset {n}: {}", preset_error(&e))))),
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
                self.preset_named(p as usize, Some(renamed.clone()));
                Ok(Some(Ok(format!("Preset {n} is now “{renamed}”."))))
            }
            Err(e) => Ok(Some(Err(format!("Couldn't rename preset {n}: {}", preset_error(&e))))),
        }
    }

    fn delete_preset(&mut self, p: u8) -> Io<Outcome> {
        let n = p as usize + 1;
        match self.with_link(|l| l.ask(&format!("preset_delete {n}"), Duration::from_secs(5)))? {
            Ok(_) => {
                self.preset_named(p as usize, None);
                let current = self.link.as_ref().and_then(|l| l.status.get("preset").cloned());
                if current.as_deref() == Some(n.to_string().as_str()) {
                    self.override_status(&[("preset".into(), "0".into())]);
                }
                Ok(Some(Ok(format!("Preset {n} deleted."))))
            }
            Err(e) => Ok(Some(Err(format!("Couldn't delete preset {n}: {}", preset_error(&e))))),
        }
    }

    fn bt_name(&mut self, name: &str) -> Io<Outcome> {
        if name.len() > 12 || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b" -_".contains(&b)) {
            return Ok(Some(Err("A Bluetooth name takes up to 12 letters, digits, spaces, - and _.".into())));
        }
        match self.with_link(|l| l.ask(&format!("btname {name}"), Duration::from_secs(2)))? {
            Ok(_) => {
                self.read_settings()?;
                Ok(Some(Ok("Bluetooth name saved. The pedal's Bluetooth restarts now, which takes about 10 seconds.".into())))
            }
            Err(e) => Ok(Some(Err(format!("Couldn't change the Bluetooth name: {}", e.trim_start_matches("btname: "))))),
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

    /// The loaded effects' code and memory; None from firmware before build 75.
    fn mods(&mut self) -> Io<Outcome> {
        let r = self.with_link(|l| l.line("mods", |t| t.strip_prefix("mods ").map(str::to_string)))?;
        self.set(|s| s.mods = r);
        Ok(None)
    }

    fn pool(&mut self) -> Io<Outcome> {
        let r = self.with_link(|l| l.line("pool", parse_pool))?;
        self.read_places()?; // (the map and the places say the same)
        self.set(|s| s.pool = r);
        Ok(None)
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

    fn delete(&mut self, kind: Kind, slot: u16) -> Io<Outcome> {
        self.busy(format!("Emptying {} slot {}", kind.what(), slot + 1));
        let r = self.with_link(|l| l.ask(&format!("delete {}{}", slot + 1, kind.arg()), Duration::from_secs(5)))?;
        self.read_slots()?;
        Ok(Some(r.map(|_| format!("{} slot {} is empty.", kind.what(), slot + 1))))
    }

    /// The job running now has no room for this (shown with its message).
    pub(super) fn no_room(&mut self, what: &'static str, name: &str, bytes: usize) {
        self.shorts += 1;
        self.short = Some(NoRoom { n: self.shorts, what, name: name.into(), bytes: bytes as u32 });
    }

    /// Delete several things, then read the lists once.
    fn delete_stored(&mut self, items: &[StoredRef]) -> Io<Outcome> {
        self.shared.cancel.store(false, Ordering::SeqCst);
        let total = items.len();
        let (mut gone, mut problems, mut stopped) = (Vec::new(), Vec::new(), false);
        for (i, x) in items.iter().enumerate() {
            if self.shared.cancel.load(Ordering::SeqCst) {
                stopped = true;
                break;
            }
            let slot = |kind: Kind| self.slots_of(kind).get(x.num as usize).cloned().flatten();
            let (name, cmd) = match x.what {
                StoredWhat::Nam => (slot(Kind::Nam), format!("delete {}", x.num + 1)),
                StoredWhat::Ir => (slot(Kind::Ir), format!("delete {} ir", x.num + 1)),
                // (only an installed one: a built-in effect takes none of the storage)
                StoredWhat::Effect => (self.module(x.num).filter(|m| m.place == "installed").map(|m| m.name), format!("fxdel {}", x.num)),
                StoredWhat::Shell => (self.installed_shell(x.num), format!("shdel {}", x.num)),
            };
            let Some(name) = name else {
                problems.push("one isn't on the pedal any more".to_string());
                continue;
            };
            self.show_progress(format!("Deleting {} of {total}: {name}", i + 1), i, total, total > 1);
            match self.with_link(|l| l.ask(&cmd, Duration::from_secs(5)))? {
                Ok(_) => gone.push(name),
                Err(e) => problems.push(format!("{name}: {e}")),
            }
        }
        let any = |f: fn(&StoredRef) -> bool| items.iter().any(f);
        if any(|x| x.what == StoredWhat::Effect) {
            self.read_modules()?;
        }
        if any(|x| x.what == StoredWhat::Shell) {
            self.read_shells()?;
        }
        if any(|x| matches!(x.what, StoredWhat::Nam | StoredWhat::Ir)) {
            self.read_slots()?;
        }
        self.room_for_effects()?;
        self.room_for_shells()?;
        let mut text = match gone.as_slice() {
            [] => "Nothing was deleted".to_string(),
            [one] => format!("Deleted {one}"),
            _ => format!("Deleted {} of {total}", gone.len()),
        };
        if let Some(p) = problems.first() {
            text += &format!(" ({p}{})", if problems.len() > 1 { ", …" } else { "" });
        }
        text += if stopped { ". Stopped." } else { "." };
        let free = { let s = self.state(); s.room.map(|r| r.free as u64).or(s.fx_store.as_ref().and_then(|f| f.free)) };
        if let (Some(f), false) = (free, gone.is_empty()) {
            text += &if f >= 1 << 20 { format!(" {:.1} MB is free now.", f as f64 / 1_048_576.0) } else { format!(" {} KB is free now.", f / 1024) };
        }
        Ok(Some(if problems.is_empty() { Ok(text) } else { Err(text) }))
    }

    /// What each saved preset plays. Quietly nothing where its flash can't be read.
    fn preset_uses(&mut self) -> Io<Outcome> {
        let mut out = None;
        if self.data_ready(fw_presets::EXPORT_BUILD, "").is_ok() {
            let used: Vec<usize> = self.state().presets.iter().enumerate().filter(|(i, n)| n.is_some() && *i < fw_presets::PRESET_COUNT).map(|(i, _)| i).collect();
            let mut all = Vec::with_capacity(used.len());
            for i in used {
                self.between()?;
                match self.preset_image(i)? {
                    Ok(Some(p)) => all.push(PresetUse { preset: i, nam: p.slots_used(Kind::Nam), ir: p.slots_used(Kind::Ir), effects: p.effects() }),
                    Ok(None) => {}
                    // (one that isn't known could play anything)
                    Err(_) => {
                        self.set(|s| s.preset_uses = None);
                        return Ok(None);
                    }
                }
            }
            out = Some(all);
        }
        self.set(|s| s.preset_uses = out);
        Ok(None)
    }

    fn slots_of(&self, kind: Kind) -> Vec<Option<String>> {
        self.state().slots_mut(kind).clone()
    }

    /// The firmware's build number (the `version` reply), 0 when unknown (before build 63).
    fn build(&self) -> u32 {
        self.state().version.as_deref().and_then(|v| fw_data::parse_version(v).0).unwrap_or(0)
    }

    /// Build 139: a slot can be saved without the Amp / Cab switching to it (`upload .. keep`, `save N keep`).
    fn saves_keep_pick(&self) -> bool {
        self.build() >= 139
    }

    fn rename_slot(&mut self, kind: Kind, slot: u16, name: &str) -> Io<Outcome> {
        if self.build() < 139 {
            return Ok(Some(Err("Renaming needs Open Stomp build 139 or later: update the firmware.".into())));
        }
        let name = fw_convert::header_name(name.trim());
        if name.is_empty() {
            return Ok(Some(Err("A name, please.".into())));
        }
        self.busy(format!("Renaming {} slot {}", kind.what(), slot + 1));
        let r = self.with_link(|l| l.ask(&format!("slotname {}{} {name}", slot + 1, kind.arg()), Duration::from_secs(5)))?;
        self.read_slots()?;
        Ok(Some(r.map(|_| format!("{} slot {} is now “{name}”.", kind.what(), slot + 1)).map_err(|e| capitalise(&e))))
    }

    fn rename_slots(&mut self, kind: Kind, items: &[SlotName]) -> Io<Outcome> {
        if let [one] = items {
            return self.rename_slot(kind, one.slot, &one.name);
        }
        if self.build() < 139 {
            return Ok(Some(Err("Renaming needs Open Stomp build 139 or later: update the firmware.".into())));
        }
        let names: Vec<String> = items.iter().map(|x| fw_convert::header_name(x.name.trim())).collect();
        if names.iter().any(String::is_empty) {
            return Ok(Some(Err("A name, please.".into())));
        }
        let (mut done, mut problem) = (0, None);
        for (i, (x, name)) in items.iter().zip(&names).enumerate() {
            self.show_progress(format!("Renaming {} of {}: {name}", i + 1, items.len()), i, items.len(), false);
            match self.with_link(|l| l.ask(&format!("slotname {}{} {name}", x.slot + 1, kind.arg()), Duration::from_secs(5)))? {
                Ok(_) => done += 1,
                Err(e) => {
                    problem = Some(format!("{} slot {}: {e}", kind.what(), x.slot + 1));
                    break;
                }
            }
        }
        self.read_slots()?;
        Ok(Some(match problem {
            None => Ok(format!("Renamed {done}.")),
            Some(p) => Err(format!("Renamed {done} of {}. {p}.", items.len())),
        }))
    }

    /// Upload a converted file, and save it when a slot is given: Ok(()) or Err(why not). Saving keeps the Amp / Cab
    /// on what they play (build 139; before, the import puts it back: [`Self::keep_picked`]).
    fn put(&mut self, kind: Kind, c: &fw_convert::Converted, slot: Option<u16>) -> Io<Result<(), String>> {
        let what = if kind == Kind::Nam { "nam" } else { "ir" };
        if slot.is_some() && let Some(why) = self.slot_no_room(kind, c.image.len()) {
            self.no_room(what, &c.name, c.image.len());
            return Ok(Err(format!("{} can't be saved: {why}", c.name)));
        }
        let keep = slot.is_some() && self.saves_keep_pick();
        let mut r = self.with_link(|l| if keep { l.upload_keep(&c.image) } else { l.upload(&c.image) })?;
        if matches!(&r, Err(e) if e == "no reply after the upload") {
            // once in a while the pedal stays silent (seen on a pack import; the retry worked): it may still be
            // waiting for bytes, and gives up after 3 s of silence ("err upload timeout"): let that pass, then again
            self.with_link(|l| l.read(Duration::from_secs(4), |x| x.starts_with("err")).map(|_| ()))?;
            r = self.with_link(|l| if keep { l.upload_keep(&c.image) } else { l.upload(&c.image) })?;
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
        let saved = self.with_link(|l| l.ask(&format!("save {}{}", n + 1, if keep { " keep" } else { "" }), Duration::from_secs(10)))?;
        self.read_room()?;
        if matches!(&saved, Err(e) if e == "save full") {
            self.no_room(what, &c.name, c.image.len());
        }
        Ok(saved.map(|_| ()).map_err(|e| {
            if e == "save full" {
                format!("there is no room left on the pedal to save {}. Delete a model, IR, effect or shell first", c.name)
            } else {
                format!("saving to slot {} failed: {e}", n + 1)
            }
        }))
    }

    /// Convert, upload, and save when a slot is given. Ok(Some(outcome)); Err only when the link broke.
    fn import(&mut self, kind: Kind, slot: Option<u16>, path: &str, name: Option<&str>) -> Io<Outcome> {
        let file = Path::new(path);
        let fname = file.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
        let count = self.slots_of(kind).len();
        if slot.is_some_and(|n| count > 0 && n as usize >= count && count <= fw_presets::SLOT_COUNT) {
            return Ok(Some(Err(format!("There are {count} slots per kind."))));
        }
        self.busy(format!("Converting {fname}"));
        let c = match convert(kind, file, name) {
            Ok(c) => c,
            Err(e) => return Ok(Some(Err(format!("{fname}: {e}")))),
        };
        self.busy(match slot {
            Some(_) => format!("Saving {}", c.name),
            None => format!("Loading {} (not saved)", c.name),
        });
        let before = if self.saves_keep_pick() { None } else { slot.and(self.picked_entry(kind)) };
        let r = self.put(kind, &c, slot)?;
        if slot.is_some() {
            self.read_slots()?;
            self.keep_picked(kind, before);
        }
        Ok(Some(match (r, slot) {
            (Err(e), _) => Err(capitalise(&e)),
            (Ok(()), None) => Ok(format!("Playing {} ({}). Not saved: it's gone after a power cycle.", c.name, c.description)),
            (Ok(()), Some(_)) => Ok(format!("Saved {} ({}).", c.name, c.description)),
        }))
    }

    fn preview_packs(&mut self, paths: &[String], renames: &fw_pack::Renames) -> Io<Outcome> {
        self.busy("Looking through the packs".into());
        self.read_slots()?;
        let (nam, ir) = (self.slots_of(Kind::Nam), self.slots_of(Kind::Ir));
        let pv = fw_pack::preview(paths, renames, &nam, &ir);
        if pv.items.is_empty() {
            let why = pv.notes.first().cloned().unwrap_or_else(|| "No .nam or .wav files there.".into());
            return Ok(Some(Err(why)));
        }
        self.set(|s| s.pack_preview = Some(pv));
        Ok(None)
    }

    fn bulk(&mut self, paths: &[String], renames: &fw_pack::Renames) -> Io<Outcome> {
        let mut notes = Vec::new();
        let items = fw_pack::plan(&fw_pack::renamed(fw_pack::collect(paths, &mut notes), renames));
        self.set(|s| s.pack_preview = None);
        if items.is_empty() {
            return Ok(Some(Err(notes.first().cloned().unwrap_or_else(|| "No .nam or .wav files there.".into()))));
        }
        self.shared.cancel.store(false, Ordering::SeqCst);
        self.read_slots()?;
        let before = if self.saves_keep_pick() { [None, None] } else { [self.picked_entry(Kind::Nam), self.picked_entry(Kind::Ir)] };
        let total = items.len();
        let (mut saved, mut skipped, mut failed, mut full) = (0, 0, 0, 0);
        let mut no_room = 0; // (build 195: a smaller one may still fit after one that doesn't)
        let mut left_bytes = 0;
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
            self.show_progress(format!("Importing {} of {total}: {}", i + 1, p.name), i, total, true);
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
            let Some(free) = fw_presets::free_slot(&slots) else {
                full += 1;
                continue;
            };
            if self.slot_no_room(kind, c.image.len()).is_some() {
                no_room += 1;
                left_bytes += taken(c.image.len()) as usize;
                continue;
            }
            match self.put(kind, &c, Some(free as u16))? {
                Ok(()) => {
                    saved += 1;
                    quiet += usize::from(c.skip > 0);
                    self.set(|s| {
                        let l = s.slots_mut(kind);
                        l.resize(l.len().max(free + 1), None);
                        l[free] = Some(c.name.clone());
                    });
                }
                Err(e) => {
                    failed += 1;
                    problems.push(format!("{fname}: {e}"));
                }
            }
        }
        self.read_slots()?;
        for (kind, b) in [Kind::Nam, Kind::Ir].into_iter().zip(before) {
            if items.iter().any(|p| p.kind == kind) {
                self.keep_picked(kind, b);
            }
        }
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
        if no_room > 0 {
            self.no_room("files", &format!("{no_room} file{}", if no_room == 1 { "" } else { "s" }), left_bytes);
            text += &format!(", {no_room} didn't fit (the pedal's storage is full: delete models, IRs, effects or shells to make room)");
        }
        if failed > 0 {
            text += &format!(", {failed} failed ({}{})", problems[0], if problems.len() > 1 { ", …" } else { "" });
        }
        text += if stopped { ". Stopped." } else { "." };
        Ok(Some(if saved == 0 && (failed > 0 || full > 0 || no_room > 0) { Err(text) } else { Ok(text) }))
    }
}

/// What a file takes of the storage: whole sectors, with its record.
pub(crate) fn taken(bytes: usize) -> u32 {
    (bytes as u32 + 64).next_multiple_of(4096)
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

/// The name a file gets when imported without one (a NAM model's own name, else the file's), after the same
/// conversion the import makes: an Err says why the file can't be imported, before anything is sent.
pub fn import_name(kind: Kind, path: &str) -> Result<String, String> {
    let file = Path::new(path);
    let fname = file.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
    convert(kind, file, None).map(|c| c.name).map_err(|e| format!("{fname}: {e}"))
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

    /// Build 189: what was written to the looper's memory for Doom, by address.
    #[derive(Default)]
    pub(super) struct SimDoom {
        pub(super) mem: std::collections::HashMap<u32, u8>,
        pub(super) running: bool,
        /// This many pieces arrive damaged.
        pub(super) garble: usize,
        at: Option<u32>,
    }
    const DOOM_BASE: u32 = 0x8072_1000;

    #[derive(Default)]
    pub(super) struct Sim {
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
        pub(super) unplugged: bool,
        /// The CC maps (v55), as `cc list ch` lists them ("g,20,delay_mix,0,100,0"; `cc` without the channel).
        cc: Vec<String>,
        /// Build 120: the Per Preset footswitches as `fsmap` lists them ("delay,0.000,1.000"; None: "-").
        fsmap: [Option<String>; 2],
        /// The chain's blocks in order (v58: free when params has chain_free=1).
        chain: Vec<String>,
        /// The screen (build 64: `fbsum`, `fb`); None: an older build.
        fb: Option<Vec<u8>>,
        /// Settings › USB › Screen sharing is off (build 65).
        fb_disabled: bool,
        /// The flash (build 66: `flashcrc`); None: an older build.
        flash: Option<Vec<u8>>,
        /// The `version` reply's text after "ok version"; None: unknown command (before build 63).
        pub(super) version: Option<String>,
        /// Build 202: `loader`.
        pub(super) loader: Option<&'static str>,
        /// A `datawrite` being received: its offset (the bytes go through `upload`).
        dw: Option<u32>,
        /// Build 195: `poolraw on` was sent; `pooldrop slots` was.
        raw: bool,
        dropped: bool,
        /// Build 195: where each slot is (kind code, slot) and the next free sector; `room`'s reply; a `lightput`'s slot.
        places: BTreeMap<(u32, usize), SlotAt>,
        next_at: u32,
        room: Option<Room>,
        lp: Option<usize>,
        /// Build 140: the looper's loop (None: an older build), the loop being loaded (`loopload`), a `loopwrite`
        /// being received (its sample).
        pub(super) doom: Option<SimDoom>,
        looper: Option<Vec<i16>>,
        loading: Option<Vec<i16>>,
        lw: Option<u32>,
        /// The offsets of the datawrite blocks taken, in order.
        written: Vec<u32>,
        /// This many `datawrite` blocks arrive damaged ("err datawrite crc").
        garble: usize,
        /// This many `fxput` files end in a time-out, their last bytes then read as a command line without an end.
        cut_fx: usize,
        /// `flashread` sends one byte short.
        short_read: bool,
        /// After this many `flashread`s and `datawrite`s, press Cancel (the worker's flag).
        cancel_at: Option<(usize, Arc<Shared>)>,
        /// The last image uploaded (`save` writes it into the flash's slot, when there is a flash).
        last_image: Vec<u8>,
        /// `presets` lists what the flash's preset sectors hold.
        flash_presets: bool,
        /// Build 131: `fxlist`'s `sum=`; None: an older build.
        fx_sum: Option<String>,
        /// Shared storage: `free=` and `big=`; with it `pool` answers too.
        pub(super) fx_room: Option<(u32, u32)>,
        /// Build 77: the effect modules (`fxlist`, `fxinfo`, `fxput`, `fxdel`, `fxrestore`); None: an older build.
        fx: Option<Vec<SimFx>>,
        /// The upload being received is an `fxput`.
        fxput: bool,
        /// UI shells (`shlist` and the rest); None: an older build.
        pub(super) shells: Option<shells::tests::SimShells>,
        /// The upload being received is a `shput`; the pedal is unplugged after this many of its bytes.
        shput: bool,
        pub(super) cut_at: Option<usize>,
        /// Commands that go unanswered, and how many more times (a pedal busy after a restart).
        pub(super) deaf: BTreeMap<String, usize>,
        late: Option<String>,
        lag: bool,
        held: Vec<u8>,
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

    /// The first build without a limit on models and IRs.
    const NO_LIMIT: u32 = 199;

    impl Sim {
        /// One with effect modules, for the tests next door.
        pub(super) fn with_effects() -> Sim {
            Sim { fx: Some(sim_modules()), ..Sim::new() }
        }

        /// A v38 pedal (100 slots per kind).
        pub(super) fn new() -> Sim {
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

        /// Build 195: a new place for a slot's image.
        fn place(&mut self, slot: (u32, usize), bytes: u32) -> u32 {
            let at = self.next_at.max(0x72_3000);
            self.next_at = at + bytes.next_multiple_of(4096);
            self.places.insert(slot, SlotAt { at, bytes, light_at: 0, light_bytes: 0 });
            at
        }

        fn at_least(&self, build: u32) -> bool {
            self.version.as_deref().and_then(|v| fw_data::parse_version(v).0).is_some_and(|b| b >= build)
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

        /// A command. From `late` on, a reply only comes once the next command has: one behind, until the Manager gets
        /// back in step (Link::resync).
        fn command(&mut self, c: &str) {
            let held = std::mem::take(&mut self.held);
            self.out.extend(held);
            let at = self.out.len();
            self.answer(c);
            self.lag |= self.late.as_deref() == Some(c);
            if c.starts_with("sync ") {
                (self.lag, self.late) = (false, None);
            }
            if self.lag {
                self.held = self.out.split_off(at).into();
            }
        }

        // (build 199: no limit on how many models and IRs)
        /// main.c `command()`, in brief.
        fn answer(&mut self, c: &str) {
            // (as the pedal answers any command it doesn't know: what Link::resync goes by)
            if c.starts_with("sync ") {
                return self.say(&format!("? {c}"));
            }
            self.got.push(c.to_string());
            if let Some(d) = self.doom.as_mut().filter(|d| d.running) {
                d.running = c != "doom stop";
                if d.running {
                    self.say("err doom is running");
                }
                return;
            }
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
                "cc" if rest.is_empty() || rest == "list ch" || rest == "list ch pd" => {
                    let g = self.cc.iter().filter(|e| e.starts_with('g')).count();
                    let ch = rest.starts_with("list ch");
                    let e: Vec<&str> = self.cc.iter().map(|e| if ch { e.as_str() } else { e.rsplit_once(',').unwrap().0 }).collect();
                    let l = format!("cc n={g}/{} {}", self.cc.len() - g, e.join(" "));
                    self.say(l.trim_end());
                }
                "fsmap" if rest.is_empty() => {
                    let s = |m: &Option<String>| m.clone().unwrap_or_else(|| "-".into());
                    let l = format!("fsmap l={} r={}", s(&self.fsmap[0]), s(&self.fsmap[1]));
                    self.say(&l);
                }
                "fsmap" => {
                    let w: Vec<&str> = rest.split(' ').collect();
                    let i = usize::from(w.get(1) == Some(&"r"));
                    match w[0] {
                        "set" => self.fsmap[i] = Some(format!("{},{:.3},{:.3}", w[2], w[3].parse::<f64>().unwrap(), w[4].parse::<f64>().unwrap())),
                        _ => self.fsmap[i] = None,
                    }
                    self.say(&format!("ok fsmap {}", w[0]));
                }
                "cc" if rest == "targets" => self.say("cc targets gate drive delay_mix volume"),
                "cc" if rest.starts_with("set ") => {
                    let w: Vec<&str> = rest.split(' ').collect();
                    let (lo, hi) = if w.len() >= 6 { (w[4], w[5]) } else { ("0", "100") };
                    let ch = w.get(6).copied().unwrap_or("0");
                    self.cc.push(format!("{},{},{},{lo},{hi},{ch}", w[1], w[2], w[3]));
                    self.say("ok cc set");
                }
                "theme_colors" => self.say("theme Midnight bg=080C10 panel=181C21 sel=293142 accent=FFB231 text=EFEBEF dim=949CAD off=4A5562 track=101418 gate=default od=default amp=default cab=default eq=default mod=default delay=default rev=default"),
                "btname" if rest.contains("Soran") => self.say("err btname: SORAN's names (JME, SORAN, STOMPBOX) can't be in it"),
                "btname" => self.say("ok btname"),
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
                "slots" => {
                    let list = if rest == "ir" { self.ir.clone() } else { self.nam.clone() };
                    if !self.at_least(NO_LIMIT) {
                        return self.numbered(list, "ok slots");
                    }
                    for (i, n) in list.iter().enumerate().filter(|(i, n)| *i < 100 || n.is_some()) {
                        self.say(&format!("{} {}", i + 1, n.as_deref().unwrap_or("(empty)")));
                    }
                    self.say(&format!("ok slots used={}", list.iter().flatten().count()))
                }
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
                "preset_new" => {
                    let n = num(rest).unwrap();
                    if self.presets[n - 1].is_some() {
                        self.say("err preset_new: not empty");
                    } else {
                        let name = format!("Preset {n}");
                        self.presets[n - 1] = Some(name.clone());
                        self.params.insert("chain_free".into(), if rest.ends_with("fixed") { 0.0 } else { 1.0 });
                        self.say(&format!("ok created {n} {name}"));
                    }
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
                "tuner" if rest == "on" || rest == "off" => self.say("ok tuner"),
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
                    let mut count = self.nam.len();
                    if self.at_least(NO_LIMIT) && n != 101 {
                        count = count.max(n);
                        self.nam.resize(count, None);
                        self.ir.resize(count, None);
                    }
                    if !(1..=count).contains(&n) || n == 101 {
                        return self.say(&format!("err slot 1..{count}"));
                    }
                    let bytes = self.last_image.len() as u32;
                    if let Some(room) = self.room.as_mut() {
                        if bytes > if kind == 2 { room.ir } else { room.nam } {
                            return self.say("err save full");
                        }
                        room.free -= bytes.next_multiple_of(4096);
                        room.nam = room.nam.min(room.free);
                        room.ir = room.ir.min(room.free);
                    }
                    let list = if kind == 2 { &mut self.ir } else { &mut self.nam };
                    list[n - 1] = Some(name.clone());
                    if self.at_least(fw_data::POOL_BUILD) {
                        let at = self.place((kind, n - 1), bytes) as usize;
                        if let Some(f) = self.flash.as_mut() {
                            f[at..at + bytes as usize].copy_from_slice(&self.last_image);
                        }
                    } else if let Some(f) = self.flash.as_mut() {
                        let o = fw_presets::slot_offset(if kind == 2 { Kind::Ir } else { Kind::Nam }, n - 1) as usize;
                        f[o..o + self.last_image.len()].copy_from_slice(&self.last_image);
                    }
                    self.say(&format!("ok saved {}{n} {name}", if kind == 2 { "ir " } else { "" }));
                }
                "loader" if self.loader.is_some() => {
                    if rest.is_empty() {
                        return self.say(&format!("loader state={}", self.loader.unwrap()));
                    }
                    if self.loader != Some("damaged") {
                        return self.say("err  loader");
                    }
                    self.loader = Some("ok");
                    self.say("ok loader")
                }
                "slotname" => {
                    let n = num(rest).unwrap();
                    let after = rest.split_once(' ').map(|x| x.1).unwrap_or("");
                    let (ir, name) = after.strip_prefix("ir ").map_or((false, after), |x| (true, x));
                    let list = if ir { &mut self.ir } else { &mut self.nam };
                    match list.get_mut(n.wrapping_sub(1)) {
                        Some(s @ Some(_)) if !name.is_empty() => {
                            *s = Some(name.to_string());
                            self.say(&format!("ok renamed {}{n} {name}", if ir { "ir " } else { "" }));
                        }
                        _ => self.say("err slotname -2"),
                    }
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
                // firmware #98: amp 2 has no model here
                "normalize" if rest.starts_with("2 ") => self.say("err normalize No model loaded"),
                "normalize" if rest.ends_with(" learn") => self.say("ok normalize learning"),
                "normalize" => self.say("ok normalize"),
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
                "mods" => self.say("mods sandbox=on code=6676/53696 ram=32768/4194304 fails=0 mod=ready:Chorus,6676,32768,loads=1"),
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
                "doom" if self.doom.is_some() => match rest {
                    "load" => self.say(&format!("ok doom base={DOOM_BASE}")),
                    _ => {
                        self.doom.as_mut().unwrap().running = true;
                        self.say("ok doom")
                    }
                },
                "loopwrite" if self.doom.is_some() => {
                    let w: Vec<u64> = rest.split(' ').filter_map(|x| x.parse().ok()).collect();
                    assert!(w[1].is_multiple_of(2) && w[1] <= 32_704);
                    self.doom.as_mut().unwrap().at = Some(DOOM_BASE + 2 * w[0] as u32);
                    self.upload = Some((w[1] as usize, w[2] as u32, Vec::new()));
                    self.say("ready");
                }
                "loopread" if self.looper.is_some() => {
                    let l = self.looper.as_ref().unwrap();
                    let w: Vec<usize> = rest.split(' ').filter_map(|x| x.parse().ok()).collect();
                    if w.is_empty() {
                        let st = if l.is_empty() { "empty" } else { "stop" };
                        return self.say(&format!("looplen {} 6516736 {st}", l.len()));
                    }
                    if w.len() != 2 || w[0] + w[1] > l.len() {
                        return self.say("err loopread <sample> <count 1-32768> (a loop, not recording)");
                    }
                    let d: Vec<u8> = l[w[0]..w[0] + w[1]].iter().flat_map(|s| s.to_le_bytes()).collect();
                    self.out.extend(format!("loopread {} {} ", w[0], w[1]).as_bytes());
                    for p in d.chunks(1536) {
                        self.out.extend(B64.encode(p).as_bytes());
                    }
                    self.out.extend(b"\r\n");
                }
                "loopload" if self.looper.is_some() => {
                    if rest == "done" {
                        return match self.loading.take() {
                            Some(l) => {
                                self.looper = Some(l);
                                self.say("ok loopload done")
                            }
                            None => self.say("err loopload done"),
                        };
                    }
                    match rest.parse::<usize>() {
                        Ok(n @ 4800..=6516736) => {
                            self.looper = Some(Vec::new());
                            self.loading = Some(vec![0; n]);
                            self.say(&format!("ok loopload {n}"))
                        }
                        _ => self.say("err loopload <samples 4800-6516736> | loopload done (USB)"),
                    }
                }
                "loopwrite" if self.looper.is_some() => {
                    let w: Vec<u64> = rest.split(' ').filter_map(|x| x.parse().ok()).collect();
                    let room = self.loading.as_ref().map_or(0, Vec::len) as u64;
                    if w.len() != 3 || !w[1].is_multiple_of(2) || w[1] > 32_704 || w[0] + w[1] / 2 > room {
                        return self.say("err loopwrite <sample> <bytes> <crc32> (after loopload)");
                    }
                    self.lw = Some(w[0] as u32);
                    self.upload = Some((w[1] as usize, w[2] as u32, Vec::new()));
                    self.say("ready");
                }
                "datawrite" if self.flash.is_some() => {
                    let w: Vec<u64> = rest.split(' ').filter_map(|x| x.parse().ok()).collect();
                    let (a, len, crc) = (w[0] as u32, w[1] as usize, w[2] as u32);
                    let build = self.version.as_deref().and_then(|v| fw_data::parse_version(v).0).unwrap_or(0);
                    let within = |o: u32, l: u32| a >= o && a as u64 + len as u64 <= (o + l) as u64;
                    let pool = [(0x20_0000, 0x1E_0000), (0x43_0000, 0x25_8000), (0x70_0000, 0x38_0000), (0xEE_0000, 0x7_8000)];
                    let inside = fw_data::AREAS.iter().enumerate().any(|(i, &(o, _))| within(o, fw_data::takes(i, build)))
                        && (build < fw_data::POOL_BUILD || self.raw || !pool.iter().any(|&(o, l)| within(o, l)));
                    if a % 4096 != 0 || len % 4096 != 0 || len == 0 || len > 0x4000 || !inside {
                        return self.say("err datawrite range");
                    }
                    self.count_down();
                    self.dw = Some(a);
                    self.upload = Some((len, crc, Vec::new()));
                    self.say("ready");
                }
                "slotat" if self.at_least(fw_data::POOL_BUILD) => {
                    let code = fw_presets::kind_code(if rest == "ir" { Kind::Ir } else { Kind::Nam });
                    let l = self.places.iter().filter(|((k, _), _)| *k == code).fold(format!("slotat {rest}"), |l, ((_, i), p)| l + &format!(" {}={},{},{},{}", i + 1, p.at, p.bytes, p.light_at, p.light_bytes));
                    self.say(&l)
                }
                "room" if self.at_least(fw_data::POOL_BUILD) => {
                    let m = self.room.unwrap_or(Room { free: 4_000_000, fx: 32_704, shell: 131_008, nam: 16_384, ir: 32_768 });
                    self.say(&format!("room free={} fx={} shell={} nam={} ir={}", m.free, m.fx, m.shell, m.nam, m.ir))
                }
                "lightput" if self.at_least(fw_data::POOL_BUILD) => {
                    let w: Vec<usize> = rest.split(' ').filter_map(|x| x.parse().ok()).collect();
                    if !self.places.contains_key(&(1, w[0] - 1)) {
                        return self.say("err lightput empty slot");
                    }
                    self.lp = Some(w[0] - 1);
                    self.upload = Some((w[1], w[2] as u32, Vec::new()));
                    self.say("ready");
                }
                "poolraw" if self.at_least(fw_data::POOL_BUILD) => {
                    self.raw = rest == "on";
                    self.say("ok poolraw")
                }
                "pooldrop" if self.at_least(fw_data::POOL_BUILD) => {
                    self.dropped = true;
                    self.say("ok pooldrop")
                }
                "flashcrc" if self.flash.is_some() => {
                    let w: Vec<usize> = rest.split(' ').filter_map(|x| x.parse().ok()).collect();
                    let crc = fw_convert::crc32(&self.flash.as_ref().unwrap()[w[0]..w[0] + w[1]]);
                    self.say(&format!("flashcrc {} {} {crc:08x}", w[0], w[1]))
                }
                "fxlist" if self.fx.is_some() => {
                    let fx = self.fx.as_ref().unwrap();
                    let used = fx.iter().filter(|m| m.place == "installed").count();
                    let mut l = format!("fxlist n={} store={used}/63 max=32704 format=2 abi=2", fx.len());
                    if let Some(sum) = &self.fx_sum {
                        l += &format!(" sum={sum}");
                    }
                    if let Some((free, big)) = self.fx_room {
                        l = l.replace("/63 ", "/256 ") + &format!(" free={free} big={big}");
                    }
                    self.say(&l)
                }
                "pool" if self.fx_room.is_some() => self.say(&format!("pool base=7340032 step=4096 map=r{}", ".".repeat(895))),
                "fxsums" if self.fx.is_some() => {
                    let l = self.fx.as_ref().unwrap().iter().fold("fxsums".to_string(), |l, m| l + &format!(" {}", fw_convert::crc32(format!("{} {} {}", m.id, m.ver, m.place).as_bytes())));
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
                "shput" if self.shells.is_some() => {
                    let w: Vec<usize> = rest.split(' ').filter_map(|x| x.parse().ok()).collect();
                    self.upload = Some((w[0], w[1] as u32, Vec::new()));
                    self.shput = true;
                    self.say("ready");
                }
                _ if cmd.starts_with("sh") && self.shells.is_some() => {
                    let l = self.shells.as_mut().unwrap().answer(cmd, rest);
                    self.say(&l)
                }
                _ => self.say(&format!("? {c}")),
            }
        }

        fn take(&mut self, data: &[u8]) {
            for &b in data {
                if self.unplugged {
                    return;
                }
                if let Some((len, crc, buf)) = self.upload.as_mut() {
                    buf.push(b);
                    if self.shput && self.cut_at == Some(buf.len()) {
                        self.unplugged = true;
                        self.cut_at = None;
                        (self.shput, self.upload) = (false, None);
                        continue;
                    }
                    if buf.len() == *len {
                        let (crc, mut buf) = (*crc, std::mem::take(buf));
                        self.upload = None;
                        if std::mem::take(&mut self.shput) {
                            let l = if fw_convert::crc32(&buf) != crc { "err shput crc".into() } else { self.shells.as_mut().unwrap().put(&buf) };
                            self.say(&l);
                            continue;
                        }
                        if std::mem::take(&mut self.fxput) {
                            let info = fw_fx::inspect(&buf);
                            match info {
                                _ if self.garble > 0 => {
                                    self.garble -= 1;
                                    self.say("err fxput crc")
                                }
                                _ if self.cut_fx > 0 => {
                                    self.cut_fx -= 1;
                                    self.say("err upload timeout");
                                    self.line.extend(b"x7");
                                }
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
                        if let Some(d) = self.doom.as_mut()
                            && let Some(at) = d.at.take()
                        {
                            if d.garble > 0 {
                                d.garble -= 1;
                                self.say("err loopwrite crc");
                            } else {
                                d.mem.extend(buf.iter().enumerate().map(|(i, b)| (at + i as u32, *b)));
                                self.say("ok loopwrite");
                            }
                            continue;
                        }
                        if let Some(at) = self.lw.take() {
                            match self.loading.as_mut() {
                                Some(l) if fw_convert::crc32(&buf) == crc => {
                                    for (i, c) in buf.as_chunks::<2>().0.iter().enumerate() {
                                        l[at as usize + i] = i16::from_le_bytes(*c);
                                    }
                                    self.say("ok loopwrite");
                                }
                                _ => self.say("err loopwrite crc"),
                            }
                            continue;
                        }
                        if let Some(i) = self.lp.take() {
                            if fw_convert::crc32(&buf) != crc {
                                self.say("err lightput crc");
                                continue;
                            }
                            let at = self.next_at;
                            self.next_at += (buf.len() as u32).next_multiple_of(4096);
                            self.flash.as_mut().unwrap()[at as usize..at as usize + buf.len()].copy_from_slice(&buf);
                            let p = self.places.get_mut(&(1, i)).unwrap();
                            (p.light_at, p.light_bytes) = (at, buf.len() as u32);
                            self.say("ok lightput");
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

    pub(super) struct Rig {
        pub(super) w: Worker,
        pub(super) sim: Arc<Mutex<Sim>>,
        events: Arc<Mutex<Vec<Event>>>,
    }

    pub(super) fn rig() -> Rig {
        rig_with(Sim::new())
    }

    pub(super) fn rig_with(sim: Sim) -> Rig {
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
        pub(super) fn got(&self) -> Vec<String> {
            std::mem::take(&mut self.sim.lock().unwrap().got)
        }
        pub(super) fn state(&self) -> FwState {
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
    fn connect_over_allows() {
        assert!(Via::Auto.allows(Transport::Usb) && Via::Auto.allows(Transport::Bluetooth));
        assert!(Via::Usb.allows(Transport::Usb) && !Via::Usb.allows(Transport::Bluetooth));
        assert!(Via::Bluetooth.allows(Transport::Bluetooth) && !Via::Bluetooth.allows(Transport::Usb));
        for v in [Via::Auto, Via::Usb, Via::Bluetooth] {
            assert_eq!(Via::of(v as u8), v);
        }
    }

    #[test]
    fn connecting_reads_the_pedal() {
        let r = rig();
        assert_eq!(r.got(), ["help", "version", "presets", "slots", "slots ir", "shlist", "settings", "themes", "cc list ch pd", "cc targets", "fsmap", "theme_colors", "fxlist"]);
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
    fn a_lost_preset_list_is_asked_for_again() {
        let deaf = BTreeMap::from([("presets".to_string(), 1)]);
        let r = rig_with(Sim { deaf, ..Sim::new() });
        assert_eq!(r.got().iter().filter(|c| *c == "presets").count(), 2);
        assert_eq!(r.state().presets[6].as_deref(), Some("Big Muff Lead"));
        assert!(r.state().message.is_none());
    }

    #[test]
    fn the_presets_show_before_the_rest_is_read() {
        let r = fx_rig();
        let ev = r.events.lock().unwrap();
        let first = ev.iter().find_map(|e| match e {
            Event::State(s) if !s.presets.is_empty() => Some(s),
            _ => None,
        });
        let s = first.expect("a state with the presets");
        assert!(s.nam_slots.is_empty() && s.modules.is_none(), "shown before the slots and modules");
    }

    #[test]
    fn a_change_made_while_reading_goes_in_between() {
        let mut r = fx_rig();
        r.got();
        let (tx, rx) = mpsc::channel();
        r.w.jobs = Some(rx);
        for v in ["0.1", "0.35"] {
            tx.send(set("drive", v)).unwrap();
        }
        tx.send(Job::RenamePreset { preset: 0, name: "Later".into() }).unwrap();
        tx.send(set("gate_thresh", "-50")).unwrap();
        r.w.run_job(Job::Refresh);
        let got = r.got();
        let at = |c: &str| got.iter().position(|g| g == c);
        assert!(at("drive 0.35").unwrap() < at("presets").unwrap(), "sent before the lists: {got:?}");
        assert!(at("drive 0.1").is_none(), "a sweep collapses");
        assert!(at("gate_thresh -50").is_none(), "what came after a longer job waits with it");
        assert_eq!(r.w.waiting.len(), 2);
        assert!(r.state().modules.is_some(), "and everything was read");
        assert_eq!(r.last_status()["drive"], "0.350");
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
        // build 138: a new preset in an empty one; one that isn't empty: the pedal's error
        r.got();
        r.w.batch(vec![Job::NewPreset { preset: 9, free: true }]);
        assert_eq!(r.got().first().map(String::as_str), Some("preset_new 10 free"));
        assert_eq!(r.state().presets[9].as_deref(), Some("Preset 10"));
        assert!(!r.state().message.unwrap().error);
        r.w.batch(vec![Job::NewPreset { preset: 9, free: false }]);
        assert_eq!(r.got().first().map(String::as_str), Some("preset_new 10 fixed"));
        assert!(r.state().message.unwrap().error);
        let j: Job = serde_json::from_str(r#"{"type":"newPreset","preset":4,"free":false}"#).unwrap();
        assert!(matches!(j, Job::NewPreset { preset: 4, free: false }));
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
        assert_eq!(r.state().cc_map, [proto::CcEntry { preset: false, cc: 20, target: Some("delay_mix".into()), lo: 10, hi: 90, ch: Some(0) }]);
        r.w.batch(vec![Job::Cc { line: "set g 20 x\npreset_delete 1".into() }]);
        assert!(r.state().message.unwrap().error);
        assert_eq!(r.got(), ["cc set g 20 delay_mix 10 90", "cc list ch pd"], "only plain cc commands go out, then the map is read");
        r.w.batch(vec![Job::Cc { line: "set g 21 drive 20 60 5".into() }]);
        assert_eq!(r.state().cc_map[1].ch, Some(5));
        let j: Job = serde_json::from_str(r#"{"type":"cc","line":"learn on"}"#).unwrap();
        assert!(matches!(j, Job::Cc { .. }));
    }

    #[test]
    fn normalize() {
        let mut r = rig();
        r.got();
        // a sweep: only the last value goes out (as with Set: any earlier value for that Amp in the batch); learn stays
        r.w.batch(vec![
            Job::Normalize { amp: 1, action: "1.5".into() },
            Job::Normalize { amp: 1, action: "2".into() },
            Job::Normalize { amp: 1, action: "learn".into() },
            Job::Normalize { amp: 1, action: "-3.5".into() },
        ]);
        assert!(r.state().message.is_none());
        assert_eq!(r.got(), ["normalize 1 learn", "normalize 1 -3.5"]);
        r.w.batch(vec![Job::Normalize { amp: 2, action: "1".into() }]);
        let m = r.state().message.unwrap();
        assert!(m.error && m.text.contains("No model loaded"), "{}", m.text);
        assert_eq!(r.got(), ["normalize 2 1"]);
        r.w.batch(vec![Job::Normalize { amp: 3, action: "1".into() }, Job::Normalize { amp: 1, action: "1;x".into() }]);
        assert!(r.got().is_empty(), "nothing else goes out");
        let j: Job = serde_json::from_str(r#"{"type":"normalize","amp":1,"action":"stop"}"#).unwrap();
        assert!(matches!(j, Job::Normalize { .. }));
    }

    #[test]
    fn fs_map() {
        let mut r = rig();
        assert_eq!(r.state().fs_map, Some(vec![None, None]));
        r.got();
        r.w.batch(vec![Job::FsMap { line: "set r delay_mix 0.2 0.6".into() }]);
        assert!(r.state().message.is_none());
        assert_eq!(r.state().fs_map, Some(vec![None, Some(proto::FsMapEntry { key: "delay_mix".into(), first: 0.2, second: 0.6 })]));
        r.w.batch(vec![Job::FsMap { line: "set r delay;mix 0 1".into() }]);
        assert!(r.state().message.unwrap().error);
        r.w.batch(vec![Job::FsMap { line: "clear r".into() }]);
        assert_eq!(r.state().fs_map, Some(vec![None, None]));
        assert_eq!(r.got(), ["fsmap set r delay_mix 0.2 0.6", "fsmap", "fsmap clear r", "fsmap"]);
        let j: Job = serde_json::from_str(r#"{"type":"fsMap","line":"clear l"}"#).unwrap();
        assert!(matches!(j, Job::FsMap { .. }));
    }

    #[test]
    fn a_loop_is_saved_as_a_wav_and_loaded_back() {
        let x: Vec<i16> = (0..70_000).map(|i| ((i * 37) % 20000 - 10000) as i16).collect();
        let sim = Sim { looper: Some(x.clone()), version: Some("1.1.2 build 140 model=3".into()), ..Sim::new() };
        let mut r = rig_with(sim);
        let dir = tempdir("loop-wav");
        let path = dir.join("loop.wav").to_string_lossy().into_owned();
        r.w.batch(vec![Job::LoopSave { path: path.clone() }]);
        let m = r.state().message.unwrap();
        assert!(!m.error, "{}", m.text);
        assert_eq!(std::fs::read(&path).unwrap(), looper::wav_bytes(&x));
        assert_eq!(r.got().iter().filter(|c| c.starts_with("loopread ")).count(), 3);
        r.sim.lock().unwrap().looper = Some(Vec::new());
        r.w.batch(vec![Job::LoopLoad { path: path.clone() }]);
        let m = r.state().message.unwrap();
        assert!(!m.error, "{}", m.text);
        assert_eq!(r.sim.lock().unwrap().looper.as_deref(), Some(&x[..]));
        assert_eq!(r.got().iter().filter(|c| c.starts_with("loopwrite ")).count(), 5);
        // an empty looper has nothing to save; older firmware can't
        r.sim.lock().unwrap().looper = Some(Vec::new());
        r.w.batch(vec![Job::LoopSave { path: path.clone() }]);
        assert!(r.state().message.unwrap().error);
        let mut old = rig_with(Sim { looper: Some(x), version: Some("1.1.2 build 139 model=3".into()), ..Sim::new() });
        old.w.batch(vec![Job::LoopSave { path }]);
        assert!(old.state().message.unwrap().text.contains("build 140"));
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
    fn with_pgen_only_its_change_rereads_the_presets() {
        let mut r = rig();
        r.status("preset=7 edited=1 pgen=4");
        r.got();
        // build 131: an edit undone (edited 1 -> 0) isn't a save any more
        r.status("preset=7 edited=0 pgen=4");
        assert!(r.got().is_empty());
        r.sim.lock().unwrap().presets[6] = Some("Saved On Pedal".into());
        r.status("preset=7 edited=0 pgen=5");
        assert_eq!(r.got(), ["presets"]);
        assert_eq!(r.state().presets[6].as_deref(), Some("Saved On Pedal"));
    }

    #[test]
    fn with_sgen_its_change_rereads_the_settings() {
        let mut r = rig();
        r.status("preset=7 edited=0 sgen=2");
        r.got();
        r.status("preset=7 edited=0 sgen=2");
        assert!(r.got().is_empty());
        r.status("preset=7 edited=0 sgen=3");
        assert_eq!(r.got().first().map(String::as_str), Some("settings"));
    }

    #[test]
    fn the_effect_list_is_kept_by_its_sum() {
        let dir = tempdir("fxcache");
        let sim = Sim { fx: Some(sim_modules()), fx_sum: Some("1234".into()), ..Sim::new() };
        let mut r = rig_with(sim);
        let got = r.got();
        assert_eq!(&got[got.len() - 7..], ["fxlist", "fxinfo 0", "fxinfo 1", "fxinfo 2", "fxinfo 3", "fxinfo 4", "fxinfo 5"]);
        let first = r.state().modules.unwrap();
        // the same sum: the list read before (from memory), no fxinfo
        r.w.connect();
        assert_eq!(r.got().last().map(String::as_str), Some("fxlist"));
        assert_eq!(r.state().modules.unwrap(), first);
        // from disk, in a new Manager
        *r.w.shared.cache_dir.lock().unwrap() = Some(dir.clone());
        r.w.fx_cache = None;
        r.w.connect();
        assert!(r.got().iter().any(|c| c == "fxinfo 5"), "nothing on disk yet: read");
        r.w.fx_cache = None;
        r.w.connect();
        assert_eq!(r.got().last().map(String::as_str), Some("fxlist"), "read from disk");
        assert_eq!(r.state().modules.unwrap(), first);
        // another sum: read again
        r.sim.lock().unwrap().fx_sum = Some("99".into());
        r.w.connect();
        assert!(r.got().iter().any(|c| c == "fxinfo 5"));
    }

    #[test]
    fn build_191_only_changed_effects_are_read_again() {
        let dir = tempdir("fxsums");
        let path = dir.join("big.osfx").to_string_lossy().into_owned();
        std::fs::write(&path, fw_fx::tests::file("jane.big", "Big One", fw_fx::K_OD, 1, 0, &[], 2000)).unwrap();
        let sim = Sim { fx: Some(sim_modules()), fx_sum: Some("1".into()), version: Some("1.2.2 build 191 model=3".into()), ..Sim::new() };
        let mut r = rig_with(sim);
        *r.w.shared.cache_dir.lock().unwrap() = Some(dir.clone());
        r.w.fx_cache = None;
        r.w.connect();
        let infos = |r: &mut Rig| r.got().into_iter().filter(|c| c.starts_with("fxinfo")).collect::<Vec<_>>();
        assert_eq!(infos(&mut r).len(), 12, "all six, twice: nothing kept");
        // installed: only that one is read
        let n = r.state().modules.unwrap().len();
        r.sim.lock().unwrap().fx_sum = Some("2".into());
        r.w.run_job(Job::FxInstall { path });
        assert_eq!(infos(&mut r), [format!("fxinfo {n}")]);
        let now = r.state().modules.unwrap();
        assert_eq!((now.len(), now[n].id.as_str()), (n + 1, "jane.big"));
        // one in the middle gone, in a new Manager (the list from disk): nothing is read, the places move up
        r.sim.lock().unwrap().fx.as_mut().unwrap().remove(2);
        r.sim.lock().unwrap().fx_sum = Some("3".into());
        r.w.fx_cache = None;
        r.w.connect();
        assert_eq!(infos(&mut r), Vec::<String>::new());
        let then = r.state().modules.unwrap();
        assert_eq!(then.iter().map(|m| m.i).collect::<Vec<_>>(), (0..n).collect::<Vec<_>>());
        assert_eq!(then[2].id, now[3].id);
    }

    #[test]
    fn shared_storage() {
        assert_eq!(parse_pool("pool base=7340032 step=4096 map=rree.s").unwrap(), Pool { base: 7_340_032, step: 4096, map: "rree.s".into() });
        for bad in ["? pool", "pool base=7340032 step=4096", "pool base=7340032 step=4096 map=rq", "pool base=16773120 step=4096 map=ee"] {
            assert_eq!(parse_pool(bad), None, "{bad}");
        }
        let path = tempdir("fxpool").join("big.osfx").to_string_lossy().into_owned();
        std::fs::write(&path, fw_fx::tests::file("jane.big", "Big One", fw_fx::K_OD, 1, 0, &[], 20_000)).unwrap();
        // older firmware: no pool, and nothing is refused before it is sent
        let mut r = rig_with(Sim { fx: Some(sim_modules()), ..Sim::new() });
        r.w.run_job(Job::Pool);
        assert!(r.state().pool.is_none() && r.state().fx_store.unwrap().big.is_none());
        r.w.run_job(Job::FxInstall { path: path.clone() });
        assert!(!r.state().message.unwrap().error);
        // shared: too big for what is free in one piece: said, not sent
        let mut r = rig_with(Sim { fx: Some(sim_modules()), fx_room: Some((90_000, 12_224)), ..Sim::new() });
        r.w.run_job(Job::Pool);
        assert_eq!(r.state().pool.unwrap().map.len(), 896);
        r.got();
        r.w.run_job(Job::FxInstall { path: path.clone() });
        let m = r.state().message.unwrap();
        assert!(m.error && m.text.contains("the largest effect that fits now is 11.9 KB"), "{}", m.text);
        assert_eq!(m.no_room.map(|x| (x.what, x.name)), Some(("effect", "Big One".into())));
        assert!(r.got().is_empty());
        // room: installed, and what fits is read again
        r.sim.lock().unwrap().fx_room = Some((90_000, 32_704));
        r.w.run_job(Job::Refresh);
        r.sim.lock().unwrap().fx_room = Some((60_000, 8128));
        r.w.run_job(Job::FxInstall { path });
        assert!(!r.state().message.unwrap().error);
        assert_eq!(r.state().fx_store.unwrap().big, Some(8128));
    }

    #[test]
    fn status_is_passed_on_while_reading() {
        // the pedal's status line comes in the middle of a reply: the pages get it before the reads end
        let mut r = rig();
        r.sim.lock().unwrap().status("preset=3 edited=0");
        r.w.with_link(|l| l.read(Duration::from_millis(20), |_| false)).unwrap();
        assert_eq!(r.last_status()["preset"], "3");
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
    fn tuner() {
        let mut r = rig();
        r.got();
        r.w.batch(vec![Job::Tuner { on: true }]);
        assert_eq!(r.got(), ["tuner on"]);
        assert_eq!(r.last_status()["tuner"], "1");
        assert!(r.state().message.is_none());
        let j: Job = serde_json::from_str(r#"{"type":"tuner","on":false}"#).unwrap();
        assert!(matches!(j, Job::Tuner { on: false }));
    }

    #[test]
    fn bluetooth_name() {
        let mut r = rig();
        r.got();
        r.w.batch(vec![Job::BtName { name: " Tiny Red ".into() }]);
        assert_eq!(r.got(), ["btname Tiny Red", "settings"]);
        assert!(r.state().message.as_ref().unwrap().text.contains("Bluetooth name saved"));
        r.w.batch(vec![Job::BtName { name: "a=b".into() }]);
        r.w.batch(vec![Job::BtName { name: "Thirteen char".into() }]);
        assert!(r.got().is_empty());
        r.w.batch(vec![Job::BtName { name: "Soran".into() }]);
        let m = r.state().message.unwrap();
        assert!(m.text.contains("Couldn't change the Bluetooth name: SORAN's"), "{}", m.text);
        let j: Job = serde_json::from_str(r#"{"type":"btName","name":""}"#).unwrap();
        assert!(matches!(j, Job::BtName { name } if name.is_empty()));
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

    pub(super) fn tempdir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("osm-fw-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Build 199: more than 100 models and IRs, past the number that stands for the USB upload.
    #[test]
    fn no_limit_on_slots() {
        let dir = tempdir("nolimit");
        let mut sim = Sim::new();
        sim.version = Some(format!("2.1.0 build {NO_LIMIT} model=3"));
        sim.ir = (0..100).map(|i| Some(format!("Cab {i}"))).collect();
        sim.nam = vec![None; 100];
        let mut r = rig_with(sim);
        assert_eq!((r.state().ir_slots.len(), r.state().nam_slots.len()), (101, 101));
        let files: Vec<String> = (0..3).map(|i| wav(&dir, &format!("New {i}.wav")).to_string_lossy().into_owned()).collect();
        r.got();
        r.w.batch(vec![Job::BulkImport { paths: files, renames: Default::default() }]);
        let saves: Vec<String> = r.got().into_iter().filter(|c| c.starts_with("save")).collect();
        assert_eq!(saves, ["save 102 keep", "save 103 keep", "save 104 keep"]);
        let s = r.state();
        assert_eq!((s.ir_slots.len(), s.ir_slots[100].as_deref(), s.ir_slots[103].as_deref()), (104, None, Some("New 2")));
        r.w.batch(vec![Job::Delete { kind: Kind::Ir, slot: 102 }]);
        assert!(r.got().contains(&"delete 103 ir".to_string()) && r.state().ir_slots[102].is_none());
        // a line that got lost is noticed, not taken for a free slot
        let lines = |t: &[&str]| (1..=100).map(|i| format!("{i} (empty)")).chain(t.iter().map(|x| x.to_string())).collect::<Vec<_>>();
        assert!(proto::parse_slots(&lines(&["102 A", "300 B", "ok slots used=2"]), 2).is_some_and(|l| l.len() == 300));
        assert!(proto::parse_slots(&lines(&["300 B", "ok slots used=2"]), 2).is_none());
    }

    /// Build 202: update mode's state is read on connecting, and mended when asked.
    #[test]
    fn update_mode_is_checked_and_mended() {
        let sim = Sim { version: Some("2.0.0 build 202 model=1".into()), loader: Some("damaged"), ..Sim::new() };
        let mut r = rig_with(sim);
        r.w.hello().unwrap();
        assert_eq!(r.state().loader.as_deref(), Some("damaged"));
        r.w.batch(vec![Job::LoaderRepair]);
        let s = r.state();
        assert_eq!(s.loader.as_deref(), Some("ok"));
        assert!(!s.message.unwrap().error);
        // one it won't touch
        r.sim.lock().unwrap().loader = Some("other");
        r.w.batch(vec![Job::LoaderRepair]);
        assert!(r.state().message.unwrap().error && r.state().loader.as_deref() == Some("other"));
        // older firmware isn't asked
        let mut old = rig_with(Sim { version: Some("2.0.0 build 201 model=1".into()), ..Sim::new() });
        old.w.hello().unwrap();
        assert!(old.state().loader.is_none() && !old.got().iter().any(|c| c.starts_with("loader")));
    }

    /// `events on`: a change is said at once, also between a list's lines, which stays whole; the log has both.
    #[test]
    fn changes_between_a_replys_lines() {
        let mut r = rig();
        r.got();
        fw_log::SEEN.with(|s| s.borrow_mut().clear());
        r.sim.lock().unwrap().out.extend(b"ev drive=0.700 midi\r\n");
        r.w.batch(vec![Job::Console { line: "presets".into() }]);
        let s = r.state();
        assert!(s.console.iter().all(|l| !l.text.starts_with("ev ")) && s.console.len() == 102, "{}", s.console.len());
        let seen = fw_log::SEEN.with(|s| s.borrow().clone());
        assert!(seen.iter().any(|e| e.topic == Topic::Effects && e.subject == "drive" && e.value == "0.7 (MIDI)"), "{seen:?}");
        assert!(seen.iter().any(|e| e.topic == Topic::Commands && e.host && e.subject == "presets"));
        assert!(seen.iter().any(|e| e.topic == Topic::Commands && !e.host && e.value.starts_with("101 lines")));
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
        // the IR in use before the import is put back: importing doesn't change the sound
        r.status("cab_ir=4.000");
        r.got();
        r.w.batch(vec![Job::Import { kind: Kind::Ir, slot: Some(98), path: f.to_string_lossy().into(), name: Some("Other".into()) }]);
        let got = r.got();
        assert_eq!(got.last().map(String::as_str), Some("cab_ir 4.000"), "{got:?}");
        assert_eq!(r.last_status()["cab_ir"], "4.000");
        // trying a file (not saved) still plays it: nothing put back
        r.w.batch(vec![Job::Import { kind: Kind::Ir, slot: None, path: f.to_string_lossy().into(), name: None }]);
        assert!(!r.got().iter().any(|c| c.starts_with("cab_ir")));
        assert_eq!(s.usb_ir.as_deref(), Some("My Cab"));
        assert!(!s.message.unwrap().error);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn build_139_saves_without_switching_and_renames_in_place() {
        let dir = tempdir("keep");
        let f = wav(&dir, "My Cab.wav");
        let mut r = rig_with(Sim { version: Some("1.1.2 build 139 model=1".into()), ..Sim::new() });
        r.status("cab_ir=4.000");
        r.got();
        r.w.batch(vec![Job::Import { kind: Kind::Ir, slot: Some(2), path: f.to_string_lossy().into(), name: Some("Room".into()) }]);
        let got = r.got();
        assert!(got[0].starts_with("upload ") && got[0].ends_with(" keep"), "{got:?}");
        assert_eq!(got[1], "save 3 keep");
        assert!(!got.iter().any(|l| l.starts_with("cab_ir")), "the pedal keeps its pick: nothing put back: {got:?}");
        // Try a File still plays the file: no keep
        r.w.batch(vec![Job::Import { kind: Kind::Ir, slot: None, path: f.to_string_lossy().into(), name: None }]);
        assert!(!r.got()[0].ends_with(" keep"));
        // rename in place
        r.w.batch(vec![Job::RenameSlot { kind: Kind::Ir, slot: 2, name: " Big Room ".into() }]);
        assert_eq!(r.got().first().map(String::as_str), Some("slotname 3 ir Big Room"));
        assert_eq!(r.state().ir_slots[2].as_deref(), Some("Big Room"));
        assert!(!r.state().message.unwrap().error);
        r.w.batch(vec![Job::RenameSlot { kind: Kind::Nam, slot: 5, name: "X".into() }]);
        assert!(r.state().message.unwrap().error, "an empty slot: the pedal's error");
        std::fs::remove_dir_all(dir).unwrap();
        // before build 139: no rename
        let mut old = rig();
        old.got();
        old.w.batch(vec![Job::RenameSlot { kind: Kind::Nam, slot: 0, name: "X".into() }]);
        assert!(old.got().is_empty());
        assert!(old.state().message.unwrap().text.contains("build 139"));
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
        r.w.batch(vec![Job::BulkImport { paths: many, renames: Default::default() }]);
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
        r.w.batch(vec![Job::PreviewPacks { paths: paths.clone(), renames: Default::default() }]);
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
        // a pack named anew in the preview: its files take the new model name; a blank name keeps the pack's own
        let cabs = pv.packs.iter().position(|m| m == "Cabs").expect("the Cabs pack");
        let mesa = pv.packs.iter().position(|m| m.starts_with("Mesa")).expect("the Mesa pack");
        let renames: fw_pack::Renames = [(cabs, "My Cabs".to_string()), (mesa, "  ".to_string())].into();
        r.w.batch(vec![Job::PreviewPacks { paths: paths.clone(), renames: renames.clone() }]);
        let pv = r.state().pack_preview.unwrap();
        let names: Vec<&str> = pv.items.iter().map(|i| i.name.as_str()).collect();
        assert!(names.contains(&"My Cabs | B") && names.contains(&"My Cabs | more C") && !names.iter().any(|n| n.starts_with("Cabs")), "{names:?}");
        assert!(names.contains(&"Mesa Rectifier 4x12 Oversized | R121"), "{names:?}");
        assert_eq!(pv.renames, renames);
        r.w.batch(vec![Job::PreviewPacks { paths: paths.clone(), renames: Default::default() }]);

        r.w.batch(vec![Job::BulkImport { paths, renames: Default::default() }]);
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
            Box::new(move || match *st.lock().unwrap() {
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
            Job::Mods,
            Job::Bench { steps: 20 },
        ]);
        assert_eq!(r.got(), ["ui cw 3", "ui ccw 1", "ui fsl", "ui fshold", "perf", "mods", "perf bench 20"]);
        let s = r.state();
        assert_eq!(s.perf.as_deref(), Some("fb_mem=3 dly_mem=3 lcd_dma=on(works) lcd_diff=on"));
        assert!(s.mods.as_deref().unwrap().starts_with("sandbox=on code=6676/53696"));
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
        assert!(s.got.iter().filter(|c| c.starts_with("flashcrc")).count() >= fw_data::blocks(2, 67).len());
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
    fn data_backups_with_effects_go_back_where_they_can() {
        // build 190: all three areas; the effects' own place is put back too
        let (mut r, flash, dir) = data_rig("data-fx", 190);
        r.sim.lock().unwrap().fx = Some(vec![SimFx { place: "installed", ..sim_modules()[0].clone() }]);
        r.w.run_job(Job::Refresh);
        let path = backed_up(&mut r, &dir);
        let (meta, areas) = fw_data::read_file(Path::new(&path)).unwrap();
        assert_eq!((meta.format, areas.len(), meta.summary.effects.len()), (2, 3, 1));
        assert!(areas[2] == area_of(&flash, 2));
        let spoil = |r: &Rig, at: &[usize]| {
            let mut s = r.sim.lock().unwrap();
            (s.written, s.raw, s.dropped) = (vec![], false, false);
            for &a in at {
                s.flash.as_mut().unwrap()[a] ^= 1;
            }
        };
        let crash = fw_data::CRASH_SECTOR & !0x3FFF;
        spoil(&r, &[0x70_8000, 0x92_0000]);
        r.w.run_job(Job::DataRestore { path: path.clone(), allow_other: false });
        assert!(!r.state().message.unwrap().error);
        assert_eq!(r.sim.lock().unwrap().written, [crash, 0x70_8000, 0x92_0000]);
        assert!(!r.sim.lock().unwrap().raw, "older firmware isn't asked");
        // a pedal whose firmware has no shells: what is theirs is left alone
        let on = |r: &mut Rig, build: u32| {
            r.sim.lock().unwrap().version = Some(format!("1.0.0 build {build} model=3"));
            r.w.set(|s| s.restart_needed = false);
            r.w.run_job(Job::Refresh);
        };
        on(&mut r, 100);
        spoil(&r, &[0x70_8000, 0x92_0000]);
        r.w.run_job(Job::DataRestore { path: path.clone(), allow_other: false });
        assert!(!r.state().message.unwrap().error);
        assert_eq!(r.sim.lock().unwrap().written, [0x70_8000]);
        // build 195, one storage: raw writes are allowed first, and only when there is something to write
        on(&mut r, 195);
        spoil(&r, &[]); // (0x920000 still differs: build 100 left it)
        r.w.run_job(Job::DataRestore { path: path.clone(), allow_other: false });
        assert!(!r.state().message.unwrap().error, "{}", r.state().message.unwrap().text);
        assert!(r.sim.lock().unwrap().raw && !r.sim.lock().unwrap().dropped && r.state().restart_needed);
        on(&mut r, 195);
        spoil(&r, &[]);
        r.w.run_job(Job::DataRestore { path, allow_other: false });
        assert!(r.state().message.unwrap().text.contains("nothing was written"));
        assert!(!r.sim.lock().unwrap().raw && !r.state().restart_needed);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn data_backups_and_one_storage() {
        // an old backup (two areas) on build 195: slots stored elsewhere go first, and the pedal restarts
        let (mut r, _, dir) = data_rig("data-pool-old", 67);
        let old = backed_up(&mut r, &dir);
        r.sim.lock().unwrap().version = Some("1.2.2 build 195 model=3".into());
        r.w.run_job(Job::Refresh);
        r.got();
        r.w.run_job(Job::DataRestore { path: old, allow_other: false });
        let m = r.state().message.unwrap();
        assert!(!m.error && m.text.contains(fw_data::RESTART), "{}", m.text);
        let got = r.got();
        let at = |c: &str| got.iter().position(|g| g.starts_with(c)).unwrap();
        assert!(at("pooldrop slots") < at("poolraw on") && at("poolraw on") < at("datawrite"));
        let _ = std::fs::remove_dir_all(dir);
        // one made on build 196 goes on 190 laid out the older way; without rights to raw writes, which 190 doesn't know
        let (mut r, _, dir) = data_rig("data-pool-new", 196);
        let img = fw_presets::tests::model(Kind::Nam, "Anywhere", 3, 7000);
        let fuzz = {
            let mut a = crate::fw_layout::tests::empty();
            crate::fw_layout::tests::slot(&mut a, 0x70_7000, 3, 41, 5, &img);
            let f = crate::fw_layout::tests::effect(&mut a, 0x21_1000, "a.fuzz", "Fuzz", 9000, 6);
            let mut s = r.sim.lock().unwrap();
            for (&(o, _), d) in fw_data::AREAS.iter().zip(&a) {
                s.flash.as_mut().unwrap()[o as usize..o as usize + d.len()].copy_from_slice(d);
            }
            f
        };
        let new = backed_up(&mut r, &dir);
        r.sim.lock().unwrap().version = Some("1.2.2 build 190 model=3".into());
        r.w.run_job(Job::Refresh);
        r.got();
        r.w.run_job(Job::DataRestore { path: new, allow_other: false });
        let m = r.state().message.unwrap();
        assert!(!m.error && m.text.contains(fw_data::RESTART) && !m.text.contains("left out"), "{}", m.text);
        assert!(r.got().iter().all(|c| c.starts_with("flashcrc") || c.starts_with("datawrite")));
        let s = r.sim.lock().unwrap();
        let flash = s.flash.as_ref().unwrap();
        let at = fw_presets::slot_offset(Kind::Nam, 41) as usize;
        assert!(flash[at..at + img.len()] == img && flash[0x70_8040..0x70_8040 + fuzz.len()] == fuzz && &flash[0x70_8000..0x70_8004] == b"FXST");
        assert!(flash[0x21_1000..0x21_2000].iter().all(|&b| b == 0xFF));
        drop(s);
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
        let one = build >= fw_data::POOL_BUILD;
        let mut sim = Sim { version: Some(format!("0.9.0 build {build} model=1")), flash_presets: true, ..Sim::new() };
        for (i, b) in light.iter().filter(|_| !one) {
            let o = (fw_presets::slot_offset(Kind::Nam, *i) + fw_light::LIGHT_OFF) as usize;
            flash[o..o + b.len()].copy_from_slice(b);
        }
        sim.nam = vec![None; 100];
        sim.ir = vec![None; 100];
        for (i, p) in presets {
            let o = fw_presets::preset_offset(*i) as usize;
            flash[o..o + 4096].copy_from_slice(&p.sector().unwrap());
        }
        for (kind, list) in [(Kind::Nam, nam), (Kind::Ir, ir)] {
            for (i, img) in list {
                let o = if one { sim.place((fw_presets::kind_code(kind), *i), img.len() as u32) } else { fw_presets::slot_offset(kind, *i) } as usize;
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
    fn build_195_slots_are_where_the_pedal_says() {
        assert_eq!(parse_slotat("slotat nam 2=8192,7888,12288,3000 100=16384,9000,0,0", "nam", 100).unwrap()[1], Some(SlotAt { at: 8192, bytes: 7888, light_at: 12288, light_bytes: 3000 }));
        for bad in ["slotat ir 1=1,2,3,4", "slotat nam 0=1,2,3,4", "slotat nam 101=1,2,3,4", "slotat nam 1=1,2,3", "slotat nam 1=16777000,7000,0,0", "? slotat nam"] {
            assert_eq!(parse_slotat(bad, "nam", 100), None, "{bad}");
        }
        let a = fw_presets::tests::model(Kind::Nam, "Amp A", 3, 9000);
        let b = fw_presets::tests::model(Kind::Ir, "Cab B", 5, 4000);
        let lead = preset("Lead", &[("amp_model", 4.0), ("cab_ir", 11.0)]);
        let mut r = pedal_on(195, &[(2, lead.clone())], &[(4, &a)], &[(11, &b)], &[]);
        let at = r.state().nam_at[4].unwrap().at;
        assert_ne!(at, fw_presets::slot_offset(Kind::Nam, 4));
        assert!(r.state().nam_at[0].is_none() && r.state().ir_at[11].is_some() && r.state().room.is_some());
        // an export reads them there
        let dir = tempdir("one-storage");
        let path = dir.join("lead.ospreset").to_string_lossy().into_owned();
        r.got();
        r.w.run_job(Job::PresetExport { preset: 2, path: path.clone() });
        assert!(!r.state().message.unwrap().error);
        assert!(r.got().contains(&format!("flashread {at} {}", a.len())));
        assert!(fw_presets::read_file(Path::new(&path)).unwrap().slots["nam.osslot"].1 == a);
        // onto another such pedal: saved through the firmware, the preset itself where it always is
        let mut dst = pedal_on(195, &[], &[], &[], &[]);
        dst.w.run_job(Job::PresetImport { path: path.clone(), mode: ImportMode::Empty, confirm: false });
        assert!(!dst.state().message.unwrap().error, "{}", dst.state().message.unwrap().text);
        assert_eq!(dst.state().nam_slots[0].as_deref(), Some("Amp A"));
        assert_eq!(dst.sim.lock().unwrap().written, [fw_presets::preset_offset(0)]);
        // ... and one without the room: said before anything is written
        let mut dst = pedal_on(195, &[], &[], &[], &[]);
        dst.sim.lock().unwrap().room = Some(Room { free: 12_288, fx: 8000, shell: 0, nam: 12_288, ir: 12_288 });
        dst.w.run_job(Job::Refresh);
        dst.got();
        dst.w.run_job(Job::PresetImport { path, mode: ImportMode::Empty, confirm: false });
        let m = dst.state().message.unwrap();
        assert!(m.error && m.text.contains("isn't enough room") && m.text.contains("Nothing was imported"), "{}", m.text);
        assert!(m.no_room.is_some_and(|x| x.what == "files" && x.bytes > 12_288));
        assert!(dst.got().iter().all(|c| !c.starts_with("upload")));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_amp_is_renamed_with_all_its_variants() {
        let a = fw_presets::tests::model(Kind::Nam, "Old | Clean", 3, 9000);
        let b = fw_presets::tests::model(Kind::Nam, "Old | Gain", 4, 9000);
        let mut r = pedal_on(195, &[], &[(4, &a), (9, &b)], &[], &[]);
        r.got();
        let job: Job = serde_json::from_str(r#"{"type":"renameSlots","kind":"nam","items":[{"slot":4,"name":"New | Clean"},{"slot":9,"name":" New | Lead "}]}"#).unwrap();
        r.w.run_job(job);
        let got = r.got();
        assert_eq!(got[..2], ["slotname 5 New | Clean", "slotname 10 New | Lead"]);
        assert_eq!(got.iter().filter(|c| *c == "slots").count(), 1);
        let s = r.state();
        assert_eq!((s.nam_slots[4].as_deref(), s.nam_slots[9].as_deref()), (Some("New | Clean"), Some("New | Lead")));
        assert_eq!(s.message.unwrap().text, "Renamed 2.");
        r.w.run_job(Job::RenameSlots { kind: Kind::Nam, items: vec![SlotName { slot: 4, name: "A".into() }, SlotName { slot: 9, name: " ".into() }] });
        assert!(r.state().message.unwrap().error && r.got().is_empty(), "none of them with a name missing");
    }

    #[test]
    fn several_things_are_deleted_at_once_and_the_presets_say_what_they_play() {
        let a = fw_presets::tests::model(Kind::Nam, "Amp A", 3, 9000);
        let b = fw_presets::tests::model(Kind::Ir, "Cab B", 5, 4000);
        let num = fw_fx::number("jane.tremolo");
        let one = preset("One", &[("amp_model", 4.0), ("cab_ir", 11.0), ("mod_type", num as f32), ("amp2_model", 7.0), ("pos_amp2", -1.0)]);
        let two = preset("Two", &[("amp_model", 4.0), ("amp2_model", 7.0), ("pos_amp2", 3.0), ("chain_free", 1.0), ("pos_cab", -1.0), ("pos_amp", 0.0)]);
        let mut r = pedal_on(195, &[(2, one), (30, two)], &[(4, &a), (7, &a)], &[(11, &b)], &[]);
        r.sim.lock().unwrap().fx = Some(sim_modules());
        r.w.run_job(Job::Refresh);
        r.w.run_job(Job::PresetUses);
        let uses = r.state().preset_uses.unwrap();
        assert_eq!(uses, [
            PresetUse { preset: 2, nam: vec![4], ir: vec![11], effects: vec![num] },
            PresetUse { preset: 30, nam: vec![4, 7], ir: vec![], effects: vec![] },
        ]);
        r.got();
        let item = |what, num| StoredRef { what, num };
        let job: Job = serde_json::from_str(&format!(r#"{{"type":"deleteStored","items":[{{"what":"nam","num":4}},{{"what":"ir","num":11}},{{"what":"effect","num":{num}}}]}}"#)).unwrap();
        r.w.run_job(job);
        let got = r.got();
        assert_eq!(got[..3], ["delete 5".to_string(), "delete 12 ir".into(), format!("fxdel {num}")]);
        assert_eq!(got.iter().filter(|c| *c == "slots").count(), 1, "the lists are read once");
        let s = r.state();
        assert!(s.nam_slots[4].is_none() && s.nam_slots[7].is_some() && s.ir_slots[11].is_none());
        assert!(!s.modules.unwrap().iter().any(|m| m.num == num));
        let m = s.message.unwrap();
        assert!(!m.error && m.text.starts_with("Deleted 3 of 3. ") && m.text.ends_with("free now."), "{}", m.text);
        // gone already, and a built-in effect (it would only be hidden): nothing is sent
        r.got();
        r.w.run_job(Job::DeleteStored { items: vec![item(StoredWhat::Nam, 4), item(StoredWhat::Effect, fw_fx::number("os.chorus"))] });
        assert!(r.state().message.unwrap().error);
        assert!(r.got().iter().all(|c| !c.starts_with("delete") && !c.starts_with("fxdel")));
    }

    #[test]
    fn build_195_a_full_storage_is_said_and_filters_go_through_the_firmware() {
        let dir = tempdir("one-full");
        let paths: Vec<String> = ["A.wav", "B.wav", "C.wav"].iter().map(|n| wav(&dir, n).to_string_lossy().into_owned()).collect();
        let mut r = pedal_on(195, &[], &[], &[], &[]);
        let full = Room { free: 0, fx: 0, shell: 0, nam: 0, ir: 0 };
        r.sim.lock().unwrap().room = Some(full);
        r.w.run_job(Job::Refresh);
        r.got();
        r.w.run_job(Job::Import { kind: Kind::Ir, slot: Some(0), path: paths[0].clone(), name: None });
        let m = r.state().message.unwrap();
        assert!(m.error && m.text.contains("storage is full. Delete a model, IR, effect or shell first"), "{}", m.text);
        let short = m.no_room.unwrap();
        assert!(short.what == "ir" && short.bytes > 72 && !short.name.is_empty());
        assert!(r.got().iter().all(|c| !c.starts_with("upload")));
        // room for two of three
        r.sim.lock().unwrap().room = Some(Room { free: 40_960, nam: 16_384, ir: 32_768, ..full });
        let one = { r.w.run_job(Job::Refresh); r.w.run_job(Job::Import { kind: Kind::Ir, slot: Some(0), path: paths[0].clone(), name: None }); r.state().room.unwrap().free };
        let size = 40_960 - one;
        r.sim.lock().unwrap().room = Some(Room { free: size + 100, nam: size + 100, ir: size + 100, ..full });
        r.w.run_job(Job::Refresh);
        r.w.run_job(Job::BulkImport { paths, renames: Default::default() });
        let m = r.state().message.unwrap();
        assert!(!m.error && m.text.contains("Imported 1 of 3") && m.text.contains("1 already on the pedal") && m.text.contains("1 didn't fit (the pedal's storage is full"), "{}", m.text);
        // a fitted filter: `lightput`, no raw write, and it shows from `slotat` alone
        let (mut r, crcs) = light_rig(195);
        assert_eq!((r.state().nam_light[0], r.state().nam_light[1]), (Some(false), None));
        r.got();
        r.w.run_job(Job::MakeLight { slot: 0 });
        let m = r.state().message.unwrap();
        assert!(!m.error, "{}", m.text);
        let got = r.got();
        assert!(got.iter().any(|c| c.starts_with("lightput 1 ")) && got.iter().all(|c| !c.starts_with("datawrite")));
        let p = r.state().nam_at[0].unwrap();
        let d = r.sim.lock().unwrap().flash.as_ref().unwrap()[p.light_at as usize..(p.light_at + p.light_bytes) as usize].to_vec();
        assert_eq!(fw_light::validate(&d, crcs[0]), Ok(()));
        assert_eq!(r.state().nam_light[0], Some(true));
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
        ble_rig_sim(module, Sim::new())
    }

    pub(super) fn ble_rig_sim(module: fw_ble::tests::FakeModule, sim: Sim) -> (Rig, Arc<Mutex<fw_ble::tests::FakeModule>>) {
        let sim = Arc::new(Mutex::new(sim));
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
        assert_eq!(r.got(), ["help", "version", "presets", "slots", "slots ir", "shlist", "settings", "themes", "cc list ch pd", "cc targets", "fsmap", "theme_colors", "fxlist"]);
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
    fn a_late_reply_over_bluetooth_isnt_taken_for_the_next_one() {
        // the models come after their wait; an earlier connection's list is still on its way too
        let mut sim = Sim { late: Some("slots".into()), ..Sim::new() };
        sim.say("1 Old");
        sim.say("ok presets");
        let (r, _) = ble_rig_sim(fw_ble::tests::FakeModule::new(5000, 64).v50(), sim);
        let s = r.state();
        assert_eq!(s.presets[0].as_deref(), Some("Clean"));
        assert_eq!(s.presets[6].as_deref(), Some("Big Muff Lead"));
        assert_eq!((s.nam_slots.len(), s.themes.len()), (100, 9));
        assert_eq!(s.ir_slots[2].as_deref(), Some("Ampeg 8x10"), "the IRs, not the models again");
        assert!(!s.settings.is_empty());
        assert_eq!(r.got().iter().filter(|c| *c == "presets").count(), 1, "right the first time");
    }

    #[test]
    fn older_firmware_takes_modules_over_usb_only() {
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
    fn a_full_line_over_bluetooth_replaces_the_status() {
        let (mut r, _) = ble_rig();
        r.status("preset=7 edited=0 tun_note=E2");
        r.sim.lock().unwrap().say("t=13.0 drive=0.500");
        r.w.poll(Duration::from_millis(20));
        assert_eq!(r.last_status()["tun_note"], "E2", "merged");
        // build 131: full=1 (the whole line): what went away goes, and full isn't kept
        r.sim.lock().unwrap().say("t=14.0 full=1 preset=7 edited=0");
        r.w.poll(Duration::from_millis(20));
        let st = r.last_status();
        assert!(!st.contains_key("tun_note") && !st.contains_key("full") && !st.contains_key("drive"), "{st:?}");
        assert_eq!(st["preset"], "7");
    }

    #[test]
    fn disconnect_leaves_the_pedal_alone_until_connect() {
        let mut r = rig();
        r.got();
        assert!(!r.w.leave() && r.state().connected);
        r.w.shared.released.store(true, Ordering::SeqCst);
        assert!(r.w.leave());
        let s = r.state();
        assert!(!s.connected && s.released && r.w.link.is_none());
        assert!(r.w.leave() && r.got().is_empty(), "nothing is sent to it");
        r.w.shared.released.store(false, Ordering::SeqCst);
        assert!(!r.w.leave() && !r.state().released);
        r.w.connect();
        assert!(r.state().connected && !r.state().released);
        // in the middle of reading the lists: not all of them first
        r.got();
        r.w.shared.released.store(true, Ordering::SeqCst);
        r.w.run_job(Job::Refresh);
        assert!(r.got().len() < 4 && r.w.link.is_none());
        assert!(r.w.leave() && r.state().released && !r.state().connected);
    }

    #[test]
    fn a_module_installs_over_bluetooth() {
        let path = tempdir("ble-fx").join("my-chorus.osfx").to_string_lossy().into_owned();
        std::fs::write(&path, fw_fx::tests::file("jane.big", "Big One", fw_fx::K_OD, 1, 0, &[], 20_000)).unwrap();
        // (damaged on the way; cut short, its last bytes read as the start of a command; neither)
        for (garble, cut_fx, sent) in [(1, 0, 2), (0, 1, 2), (0, 0, 1)] {
            let sim = Sim { fx: Some(sim_modules()), version: Some(format!("1.2.2 build {MODULE_BLE_BUILD} model=3")), garble, cut_fx, ..Sim::new() };
            let (mut r, _m) = ble_rig_sim(fw_ble::tests::FakeModule::new(5000, 64).v50(), sim);
            r.got();
            r.w.run_job(Job::FxInstall { path: path.clone() });
            let m = r.state().message.unwrap();
            assert!(!m.error && m.text.starts_with("Installed "), "{}", m.text);
            assert_eq!(r.got().iter().filter(|c| c.starts_with("fxput ")).count(), sent);
        }
    }

    /// Install the module `FX_FILE` on a real pedal over this computer's Bluetooth, `FX_TIMES` times (default 1):
    /// `FX_FILE=x.osfx cargo test -p open-stomp-manager real_pedal_module_over_bluetooth -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_pedal_module_over_bluetooth() {
        let path = std::env::var("FX_FILE").expect("FX_FILE: the .osfx file");
        let times: usize = std::env::var("FX_TIMES").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
        let mut central = fw_ble::Central::spawn();
        let open: Opener = Box::new(move || {
            let port = central.find()?;
            let opened = central.open(&port);
            Some((port, opened))
        });
        let mut w = Worker::new(Box::new(|_| {}), open, Shared::new());
        let start = Instant::now();
        while !w.state().connected && start.elapsed() < Duration::from_secs(45) {
            w.connect();
            std::thread::sleep(Duration::from_millis(300));
        }
        assert!(w.state().connected, "no pedal over Bluetooth");
        println!("connected and read in {:.1} s: {:?}, {} modules", start.elapsed().as_secs_f32(), w.state().version, w.state().modules.as_ref().map_or(0, Vec::len));
        for i in 0..times {
            let t = Instant::now();
            w.run_job(Job::FxInstall { path: path.clone() });
            let m = w.state().message.clone().unwrap();
            println!("{}: {:.1} s: {}", i + 1, t.elapsed().as_secs_f32(), m.text);
            assert!(!m.error, "{}", m.text);
        }
    }

    #[test]
    fn over_bluetooth() {
        let (mut r, module) = ble_rig();
        // the empty frame that starts the tunnel puts nothing into the pedal's line reader
        assert_eq!(r.got(), ["help", "version", "presets", "slots", "slots ir", "shlist", "settings", "themes", "cc list ch pd", "cc targets", "fsmap", "theme_colors", "fxlist"]);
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
