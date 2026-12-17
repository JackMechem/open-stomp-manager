//! Install firmware: back up a stock pedal's flash, check an update file against that backup, watch for the pedal in
//! update mode, and flash. The safety logic is the `open-stomp-flash` crate (open-stomp-firmware/flasher); this module
//! wires it to the app: where backups live, the hub's MIDI link lent to the backup read, the update-mode device, and
//! the events the Install page follows.
//!
//! * Backup: read through the stock firmware (V1.1.1) over the hub's own MIDI connection ([`Lease`] / [`LeasedLink`]:
//!   the hub stops its own traffic and passes the pedal's messages here), saved to Documents/Open Stomp/Backups as
//!   `<model>-<YYYY-MM-DD-HHMM>.bin` with a JSON sidecar ([`BackupStore`]). A backup is never overwritten; flash dumps
//!   the user puts in that folder are taken in too.
//! * Check: [`check`] runs the crate's gate against a chosen backup, or (the user skipped the backup) against the model
//!   chosen, and returns a [`CheckSummary`] (never the predicted flash) with a confirm token naming the file's SHA-256
//!   and that choice.
//! * Flash: [`run_flash`] takes the file and backup again, compares the token, approves the file itself
//!   (`usb::approve`), and only then opens the one update-mode device. Nothing else talks to that device meanwhile:
//!   the watcher and the flash share one [`UpdateBus`] behind a mutex.
//!
//! Events: `install-backup` ([`BackupJob`]), `install-flash` ([`FlashJob`]), `install-device` ([`DeviceStatus`]).

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use chrono::{DateTime, Local};
use open_stomp::Origin;
use open_stomp::device::{Status, Update};
use open_stomp_flash::backup::{self as flash_backup, PedalLink};
use open_stomp_flash::dfu::{self, DfuFile, FLASH_SIZE};
use open_stomp_flash::gate::{self, Kind as GateKind, Verdict};
use open_stomp_flash::sha256::{hex, sha256};
use open_stomp_flash::usb::{self, UpdatePort};
use open_stomp_flash::crc32;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

/// The largest file taken as an update (SORAN's official file is about 16 MB).
const MAX_FILE: u64 = 32 << 20;
/// How often the update-mode device is looked for while the Install page is open.
const WATCH_EVERY: Duration = Duration::from_millis(500);
/// Regions whose CRC the sidecar keeps, to tell which backup belongs to a connected pedal (firmware build 66 on:
/// `flashcrc`): the boot program and the unit config (per unit; an update never writes them).
pub const ID_REGIONS: [(&str, u32, u32); 2] = [("boot", 0, 0x10000), ("config", 0x10000, 0x10000)];

// ───────────────────────────── the hub's MIDI link, lent ─────────────────────────────

/// The hub's side of a backup borrowing its MIDI link: while it exists the hub sends nothing of its own, forwards
/// every message from the pedal here instead of applying it, and ends the loan when the connection changes.
pub struct Lease {
    pub id: u64,
    port: String,
    to_link: Sender<Vec<u8>>,
}

/// What the hub does with an update while a lease is out.
#[derive(Debug, PartialEq, Eq)]
pub enum Route {
    /// Handle it as usual (port lists, notes, sync progress).
    Pass,
    /// Taken by the lease (a message from or to the pedal): not applied, not logged.
    Consumed,
    /// The connection changed or the borrower is gone: end the lease, then handle the update as usual.
    End,
}

impl Lease {
    /// A lease on the connection to `port`, and the receiving end for the borrower.
    pub fn new(id: u64, port: String) -> (Lease, Receiver<Vec<u8>>) {
        let (tx, rx) = mpsc::channel();
        (Lease { id, port, to_link: tx }, rx)
    }

    pub fn route(&self, u: &Update) -> Route {
        match u {
            Update::Message { origin: Origin::Pedal, bytes, .. } => {
                if self.to_link.send(bytes.clone()).is_ok() { Route::Consumed } else { Route::End }
            }
            Update::Message { origin: Origin::Host, .. } => Route::Consumed,
            Update::Status(Status::Connected { port, output: true }) if *port == self.port => Route::Pass,
            Update::Status(_) | Update::Reset => Route::End,
            _ => Route::Pass,
        }
    }
}

/// What the hub knows about the pedal it lends.
#[derive(Clone, Debug)]
pub struct PedalInfo {
    pub firmware: Option<String>,
    pub product: Option<String>,
}

/// The borrower's side: a [`PedalLink`] for the crate's backup read. Sends go through the hub (which drops them once
/// the lease has ended); dropping the link ends the lease.
pub struct LeasedLink {
    send: Box<dyn Fn(Vec<u8>) + Send>,
    rx: Receiver<Vec<u8>>,
    end: Option<Box<dyn FnOnce() + Send>>,
}

impl LeasedLink {
    pub fn new(send: Box<dyn Fn(Vec<u8>) + Send>, rx: Receiver<Vec<u8>>, end: Box<dyn FnOnce() + Send>) -> LeasedLink {
        LeasedLink { send, rx, end: Some(end) }
    }
}

impl PedalLink for LeasedLink {
    fn send(&mut self, msg: Vec<u8>) {
        (self.send)(msg);
    }
    fn recv(&mut self, timeout: Duration) -> Option<Vec<u8>> {
        // (a lease the hub ended answers None at once: the read then fails quickly instead of waiting out each try)
        if timeout.is_zero() { self.rx.try_recv().ok() } else { self.rx.recv_timeout(timeout).ok() }
    }
}

impl Drop for LeasedLink {
    fn drop(&mut self) {
        if let Some(end) = self.end.take() {
            end();
        }
    }
}

// ───────────────────────────── backups on disk ─────────────────────────────
//
// The folder is the user's (Documents/Open Stomp/Backups): besides the Manager's own backups, any 16 MB flash dump
// put there (the older tools' `fwread dump`) is taken in. A `.bin` is never changed, renamed or moved: an imported one
// gets a sidecar written beside it once it passes the checks; one that fails is listed, unusable, with the reason.

/// The JSON sidecar beside each backup (`<id>.json`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BackupMeta {
    /// "Dual Stomp", "Tiny Stomp", …: the product name the pedal gave, else what the probe or the boot program says.
    pub model: String,
    pub product: Option<String>,
    /// The firmware it was read from ("V1.1.1"); unknown for an imported file.
    pub firmware: Option<String>,
    /// What the probe found ("Dual Stomp / Dual Stomp Lite" or "Tiny Stomp").
    pub unit: Option<String>,
    /// Where this unit's boot program copies the app from ("0x60040000"), if known.
    pub boot: Option<String>,
    pub size: usize,
    pub sha256: String,
    /// CRC-32 of the whole file, 8 hex digits.
    pub crc32: String,
    /// CRC-32 of [`ID_REGIONS`] by name (8 hex digits each).
    #[serde(default)]
    pub regions: Vec<(String, String)>,
    /// RFC 3339, local time (an imported file: its modification time).
    pub date: String,
    /// The Manager that read it, or that took the file in.
    #[serde(default)]
    pub app: Option<String>,
    /// "manager": read by this app; "imported": a file put in the folder.
    #[serde(default = "manager")]
    pub source: String,
}

fn manager() -> String {
    "manager".into()
}

/// One `.bin` in the folder, as the Install page lists it.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BackupInfo {
    /// The file name without `.bin`: what the commands take.
    pub id: String,
    pub file: String,
    pub path: String,
    /// Usable: its size and SHA-256 are what its sidecar says, and it passes the crate's sanity check.
    pub valid: bool,
    /// Why not, when it isn't.
    pub problem: Option<String>,
    pub meta: Option<BackupMeta>,
    /// What the boot address says the unit is ("Tiny Stomp", ...).
    pub boot_model: Option<&'static str>,
}

/// What reading a `.bin` once tells (kept while its size and modification time stay the same).
struct Facts {
    sha256: String,
    crc32: u32,
    regions: Vec<(String, String)>,
    sanity: Result<(), String>,
    boot: Option<u32>,
    unit: Option<&'static str>,
}

/// By file name: (size, modification time, what the file holds).
type FactsCache = HashMap<String, (u64, SystemTime, Arc<Facts>)>;

pub struct BackupStore {
    pub dir: PathBuf,
    cache: Mutex<FactsCache>,
    /// A save and a scan never run together (a scan would take a half-saved backup for a dropped-in file).
    busy: Mutex<()>,
    /// Files read and hashed so far (the tests check the cache).
    pub hashed: AtomicUsize,
}

fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-').to_owned();
    if out.is_empty() { "pedal".into() } else { out }
}

/// The two models' boot addresses (where the boot program copies the app from) and names.
pub const MODELS: [(u32, &str); 2] = [(dfu::APP_BASE, "Dual Stomp / Dual Stomp Lite"), (dfu::APP_BASE + 0x40000, "Tiny Stomp")];

/// The model a flash belongs to, from its unit config at 0x60010000 ("BOOT JME=<n>", written at the factory; an
/// update never touches it): 1 the Dual Stomp, 2 the Dual Stomp Lite, 3 the Tiny Stomp (the three units read so far).
pub fn unit_model(flash: &[u8]) -> Option<&'static str> {
    let c = flash.get(0x10000..0x10000 + 10)?;
    match c {
        b"BOOT JME=1" => Some("Dual Stomp"),
        b"BOOT JME=2" => Some("Dual Stomp Lite"),
        b"BOOT JME=3" => Some("Tiny Stomp"),
        _ => None,
    }
}

fn boot_model(boot: Option<u32>) -> Option<&'static str> {
    let b = boot?;
    MODELS.iter().find(|(a, _)| *a == b).map(|(_, n)| *n)
}

fn parse_hex(s: &str) -> Option<u32> {
    u32::from_str_radix(s.trim_start_matches("0x"), 16).ok()
}

/// CRC-32s of [`ID_REGIONS`] of a flash image.
pub fn region_crcs(flash: &[u8]) -> Vec<(String, String)> {
    ID_REGIONS
        .iter()
        .filter(|(_, at, len)| flash.len() >= (*at + *len) as usize)
        .map(|(name, at, len)| (name.to_string(), format!("{:08x}", crc32(&flash[*at as usize..(*at + *len) as usize]))))
        .collect()
}

/// An id as [`BackupStore::list`] gives it: a file stem, never a path (any other character is fine).
fn valid_id(id: &str) -> Result<(), String> {
    let ok = !id.is_empty() && !id.starts_with('.') && !id.contains(['/', '\\', '\0']);
    if ok { Ok(()) } else { Err(format!("not a backup: {id}")) }
}

/// The stem of a `.bin` file name (any case), if it is one the folder lists (not hidden).
fn bin_stem(name: &str) -> Option<&str> {
    let (stem, ext) = name.rsplit_once('.')?;
    (ext.eq_ignore_ascii_case("bin") && valid_id(stem).is_ok()).then_some(stem)
}

fn rfc3339(t: SystemTime) -> String {
    DateTime::<Local>::from(t).to_rfc3339()
}

impl BackupStore {
    pub fn new(dir: PathBuf) -> BackupStore {
        BackupStore { dir, cache: Mutex::new(HashMap::new()), busy: Mutex::new(()), hashed: AtomicUsize::new(0) }
    }

    fn info(&self, id: &str, file: &str, meta: Option<BackupMeta>, problem: Option<String>) -> BackupInfo {
        let boot = meta.as_ref().and_then(|m| m.boot.as_deref()).and_then(parse_hex);
        BackupInfo {
            id: id.to_owned(),
            file: file.to_owned(),
            path: self.dir.join(file).display().to_string(),
            valid: problem.is_none() && meta.is_some(),
            problem,
            meta,
            boot_model: boot_model(boot),
        }
    }

    /// The `.bin` of `id` (`.bin` in any case).
    fn bin_path(&self, id: &str) -> Result<PathBuf, String> {
        valid_id(id)?;
        let p = self.dir.join(format!("{id}.bin"));
        if p.is_file() {
            return Ok(p);
        }
        fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .find(|n| bin_stem(n) == Some(id))
            .map(|n| self.dir.join(n))
            .ok_or_else(|| format!("no backup {id}"))
    }

    /// What the file holds, from the cache while its size and modification time stay the same.
    fn facts(&self, name: &str, path: &Path, size: u64, mtime: SystemTime) -> Result<Arc<Facts>, String> {
        if let Some((s, t, f)) = self.cache.lock().unwrap().get(name)
            && *s == size
            && *t == mtime
        {
            return Ok(f.clone());
        }
        let data = fs::read(path).map_err(|e| format!("can't be read: {e}"))?;
        self.hashed.fetch_add(1, Ordering::SeqCst);
        let f = Arc::new(Facts {
            sha256: hex(&sha256(&data)),
            crc32: crc32(&data),
            regions: region_crcs(&data),
            sanity: flash_backup::sanity(&data),
            boot: gate::boot_source(&data),
            unit: unit_model(&data),
        });
        self.cache.lock().unwrap().insert(name.to_owned(), (size, mtime, f.clone()));
        Ok(f)
    }

    /// Save a backup read from the pedal: a new `<model>-<date>[-n].bin` (never one that exists) and its sidecar.
    pub fn save(&self, model: &str, product: Option<&str>, firmware: &str, unit: &str, data: &[u8], now: DateTime<Local>) -> Result<BackupInfo, String> {
        let _busy = self.busy.lock().unwrap_or_else(|e| e.into_inner());
        let err = |p: &Path, e: io::Error| format!("{}: {e}", p.display());
        fs::create_dir_all(&self.dir).map_err(|e| err(&self.dir, e))?;
        let base = format!("{}-{}", slug(model), now.format("%Y-%m-%d-%H%M"));
        let (id, mut file) = (1..1000)
            .find_map(|n| {
                let id = if n == 1 { base.clone() } else { format!("{base}-{n}") };
                if self.dir.join(format!("{id}.json")).exists() {
                    return None;
                }
                match OpenOptions::new().write(true).create_new(true).open(self.dir.join(format!("{id}.bin"))) {
                    Ok(f) => Some(Ok((id, f))),
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => None,
                    Err(e) => Some(Err(e)),
                }
            })
            .ok_or_else(|| format!("{}: no free file name for {base}", self.dir.display()))?
            .map_err(|e| err(&self.dir, e))?;
        let bin = self.dir.join(format!("{id}.bin"));
        if let Err(e) = file.write_all(data).and_then(|_| file.sync_all()) {
            drop(file);
            let _ = fs::remove_file(&bin);
            return Err(err(&bin, e));
        }
        let boot = gate::boot_source(data);
        let meta = BackupMeta {
            model: model.to_owned(),
            product: product.map(str::to_owned),
            firmware: Some(firmware.to_owned()),
            unit: Some(unit.to_owned()),
            boot: boot.map(|b| format!("{b:#010x}")),
            size: data.len(),
            sha256: hex(&sha256(data)),
            crc32: format!("{:08x}", crc32(data)),
            regions: region_crcs(data),
            date: now.to_rfc3339(),
            app: Some(format!("Open Stomp Manager {}", crate::version_long())),
            source: manager(),
        };
        self.write_sidecar(&id, &meta)?;
        Ok(self.info(&id, &format!("{id}.bin"), Some(meta), None))
    }

    fn write_sidecar(&self, id: &str, meta: &BackupMeta) -> Result<(), String> {
        let json = self.dir.join(format!("{id}.json"));
        let text = serde_json::to_string_pretty(meta).map_err(|e| e.to_string())?;
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&json)
            .and_then(|mut f| f.write_all(text.as_bytes()))
            .map_err(|e| format!("{}: {e}", json.display()))
    }

    /// One `.bin`: checked against its sidecar, or (without one) taken in as an imported backup if it passes.
    fn entry(&self, id: &str, name: &str) -> BackupInfo {
        let path = self.dir.join(name);
        let (size, mtime) = match fs::metadata(&path) {
            Ok(m) => (m.len(), m.modified().unwrap_or(SystemTime::UNIX_EPOCH)),
            Err(e) => return self.info(id, name, None, Some(format!("can't be read: {e}"))),
        };
        let side = self.dir.join(format!("{id}.json"));
        if side.exists() {
            let meta: BackupMeta = match fs::read_to_string(&side).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string())) {
                Ok(m) => m,
                Err(e) => return self.info(id, name, None, Some(format!("its sidecar {id}.json can't be read ({e})"))),
            };
            let problem = if size != meta.size as u64 {
                Some(format!("the file changed since it was saved: {size} bytes, not {}", meta.size))
            } else {
                match self.facts(name, &path, size, mtime) {
                    Err(e) => Some(e),
                    Ok(f) if f.sha256 != meta.sha256 => Some("the file changed since it was saved: its SHA-256 differs".into()),
                    Ok(f) => f.sanity.clone().err().map(|why| format!("fails a check: {why}")),
                }
            };
            return self.info(id, name, Some(meta), problem);
        }
        if size != FLASH_SIZE as u64 {
            return self.info(id, name, None, Some(format!("{size} bytes: not a 16 MB flash backup")));
        }
        let f = match self.facts(name, &path, size, mtime) {
            Ok(f) => f,
            Err(e) => return self.info(id, name, None, Some(e)),
        };
        if let Err(why) = &f.sanity {
            return self.info(id, name, None, Some(format!("not a backup of one of these pedals: {why}")));
        }
        let meta = BackupMeta {
            model: f.unit.or(boot_model(f.boot)).unwrap_or("Unknown pedal").to_owned(),
            product: None,
            firmware: None,
            unit: f.unit.or(boot_model(f.boot)).map(str::to_owned),
            boot: f.boot.map(|b| format!("{b:#010x}")),
            size: FLASH_SIZE,
            sha256: f.sha256.clone(),
            crc32: format!("{:08x}", f.crc32),
            regions: f.regions.clone(),
            date: rfc3339(mtime),
            app: Some(format!("Open Stomp Manager {}", crate::version_long())),
            source: "imported".into(),
        };
        match self.write_sidecar(id, &meta) {
            Ok(()) => self.info(id, name, Some(meta), None),
            Err(e) => self.info(id, name, None, Some(format!("couldn't write its sidecar: {e}"))),
        }
    }

    /// Every `.bin` in the folder, usable ones newest first, then the others. Files hash again only when their size
    /// or modification time changed.
    pub fn list(&self) -> Vec<BackupInfo> {
        let _busy = self.busy.lock().unwrap_or_else(|e| e.into_inner());
        let Ok(rd) = fs::read_dir(&self.dir) else { return Vec::new() };
        let mut names: Vec<String> = rd.flatten().filter(|e| e.path().is_file()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        let mut out: Vec<BackupInfo> =
            names.iter().filter_map(|n| bin_stem(n).map(|id| (id.to_owned(), n))).map(|(id, n)| self.entry(&id, n)).collect();
        self.cache.lock().unwrap().retain(|n, _| names.contains(n));
        let date = |b: &BackupInfo| b.meta.as_ref().and_then(|m| DateTime::parse_from_rfc3339(&m.date).ok());
        out.sort_by(|a, b| b.valid.cmp(&a.valid).then_with(|| date(b).cmp(&date(a))).then_with(|| a.id.cmp(&b.id)));
        out
    }

    pub fn path(&self, id: &str) -> Result<PathBuf, String> {
        self.bin_path(id)
    }

    /// A backup's data, checked: the size and SHA-256 its sidecar names, and the crate's sanity check.
    pub fn load(&self, id: &str) -> Result<(BackupInfo, Vec<u8>), String> {
        let bin = self.bin_path(id)?;
        let json = self.dir.join(format!("{id}.json"));
        let meta: BackupMeta = fs::read_to_string(&json)
            .map_err(|e| format!("{}: {e}", json.display()))
            .and_then(|t| serde_json::from_str(&t).map_err(|e| format!("{}: {e}", json.display())))?;
        let data = fs::read(&bin).map_err(|e| format!("{}: {e}", bin.display()))?;
        let name = bin.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if data.len() != meta.size || hex(&sha256(&data)) != meta.sha256 {
            return Err(format!("The backup {name} is not the file that was saved (its size or SHA-256 differs). Use another backup."));
        }
        flash_backup::sanity(&data).map_err(|why| format!("The backup {name} fails a check: {why}."))?;
        Ok((self.info(id, &name, Some(meta), None), data))
    }

    /// Copy a backup to `dest` ("Save a copy…").
    pub fn export(&self, id: &str, dest: &Path) -> Result<(), String> {
        let src = self.bin_path(id)?;
        if fs::canonicalize(dest).ok() == fs::canonicalize(&src).ok() {
            return Err("That is the backup itself.".into());
        }
        fs::copy(&src, dest).map(|_| ()).map_err(|e| format!("{}: {e}", dest.display()))
    }
}

/// The ids of the usable backups whose [`ID_REGIONS`] CRCs equal `crcs` (as the pedal reports them).
pub fn matching(backups: &[BackupInfo], crcs: &[(String, u32)]) -> Vec<String> {
    backups
        .iter()
        .filter(|b| b.valid)
        .filter(|b| {
            let regions = b.meta.as_ref().map(|m| m.regions.as_slice()).unwrap_or_default();
            !crcs.is_empty() && crcs.iter().all(|(name, crc)| regions.iter().any(|(n, c)| n == name && parse_hex(c) == Some(*crc)))
        })
        .map(|b| b.id.clone())
        .collect()
}

// ───────────────────────────── the backup read ─────────────────────────────

/// The backup job, as the `install-backup` event carries it.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BackupJob {
    /// probing, reading, saving, done, failed, cancelled
    pub stage: &'static str,
    pub done: usize,
    pub total: usize,
    pub text: String,
    pub backup: Option<BackupInfo>,
    pub started_ms: u64,
}

/// Probe, read the whole flash and save it. `progress` sees each stage; `cancel` stops the read (nothing is saved).
pub fn run_backup(
    link: &mut dyn PedalLink,
    pedal: &PedalInfo,
    store: &BackupStore,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(&'static str, usize, usize),
) -> Result<BackupInfo, flash_backup::Error> {
    let firmware = pedal.firmware.clone().unwrap_or_default();
    if firmware.is_empty() {
        // (any stock firmware is tried: on one other than V1.1.1 the read's buffer is searched for first)
        return Err(flash_backup::Error::Firmware("(not read yet)".into()));
    }
    progress("probing", 0, 1);
    let (base, unit) = flash_backup::probe(link, &firmware)?;
    let data = flash_backup::read_flash(link, base, &mut |done, total| {
        progress("reading", done, total);
        !cancel.load(Ordering::SeqCst)
    })?;
    progress("saving", 1, 1);
    // (every unit reports the same product name, "JME STOMPBOX": the unit config tells them apart)
    let model = unit_model(&data).or_else(|| pedal.product.as_deref().filter(|p| !p.trim().is_empty())).unwrap_or(unit);
    store.save(model, pedal.product.as_deref(), &firmware, unit, &data, Local::now()).map_err(flash_backup::Error::Bad)
}

// ───────────────────────────── checking a file ─────────────────────────────

/// Where the file to flash comes from. (A file the app downloads or ships would be another variant here, read in
/// [`source_bytes`].)
#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Source {
    /// A file the user chose.
    File { path: String },
    /// The pedal's own firmware, put back from the chosen backup (`dfu::restore_file`).
    Restore,
}

/// What the file is checked against: a backup of this pedal, or (the user skipped the backup) only the model chosen.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum BackupChoice {
    Backup { id: String },
    /// `boot`: one of [`MODELS`] (0x60040000 Dual Stomp / Lite, 0x60080000 Tiny Stomp).
    None { boot: u32 },
}

impl BackupChoice {
    /// The choice as the confirm token names it ("backup-<id>" / "none-60040000"): the two can't be mistaken.
    pub fn key(&self) -> String {
        match self {
            BackupChoice::Backup { id } => format!("backup-{id}"),
            BackupChoice::None { boot } => format!("none-{boot:08x}"),
        }
    }
}

/// A choice made real: the backup's checked data, or the model.
pub enum Against {
    Backup(Vec<u8>),
    Model(u32),
}

pub fn resolve(store: &BackupStore, choice: &BackupChoice) -> Result<Against, String> {
    match choice {
        BackupChoice::Backup { id } => Ok(Against::Backup(store.load(id)?.1)),
        BackupChoice::None { boot } => {
            if MODELS.iter().any(|(b, _)| b == boot) {
                Ok(Against::Model(*boot))
            } else {
                Err(format!("{boot:#x} is not one of the pedal models"))
            }
        }
    }
}

const RESTORE_NEEDS_BACKUP: &str = "Putting back the original firmware needs a backup of this pedal.";

/// The file's name and bytes.
pub fn source_bytes(source: &Source, against: &Against) -> Result<(String, Vec<u8>), String> {
    match source {
        Source::File { path } => {
            let p = Path::new(path);
            let len = fs::metadata(p).map_err(|e| format!("{path}: {e}"))?.len();
            if len > MAX_FILE {
                return Err(format!("{path} is {} MB: too big to be an update file", len >> 20));
            }
            let bytes = fs::read(p).map_err(|e| format!("{path}: {e}"))?;
            Ok((p.file_name().map_or_else(|| path.clone(), |n| n.to_string_lossy().into_owned()), bytes))
        }
        Source::Restore => match against {
            Against::Backup(b) => Ok(("Original firmware, from the backup".into(), dfu::restore_file(b))),
            Against::Model(_) => Err(RESTORE_NEEDS_BACKUP.into()),
        },
    }
}

/// What the frontend shows of a verdict. The predicted flash stays here.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CheckSummary {
    pub ok: bool,
    /// openStomp, official, restore, unknown
    pub kind: &'static str,
    pub failures: Vec<String>,
    /// Without a backup the first is the crate's "NO BACKUP: …".
    pub notes: Vec<String>,
    /// "0.9.0 build 65", for an Open Stomp file that carries it.
    pub version: Option<String>,
    /// Empty without a backup (nothing to compare with).
    pub changes: Vec<Change>,
    /// Where the boot program copies the app from, and what that says the unit is.
    pub boot: Option<String>,
    pub boot_model: Option<&'static str>,
    pub file_name: String,
    pub file_size: usize,
    pub sha256: String,
    /// The backup checked against; None without one.
    pub backup: Option<String>,
    pub no_backup: bool,
    /// What `install_flash` must be given back: the file's SHA-256 and the backup choice, so a stale page can't flash
    /// another file, against another backup or for another model.
    pub token: String,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Change {
    pub from: String,
    pub to: String,
    pub region: &'static str,
}

fn kind_name(k: GateKind) -> &'static str {
    match k {
        GateKind::OpenStomp => "openStomp",
        GateKind::Official => "official",
        GateKind::Restore => "restore",
        GateKind::Unknown => "unknown",
    }
}

pub fn token(file: &[u8], choice: &BackupChoice) -> String {
    format!("{}:{}", hex(&sha256(file)), choice.key())
}

pub fn summarize(v: &Verdict, file_name: &str, file: &[u8], choice: &BackupChoice) -> CheckSummary {
    let sha = hex(&sha256(file));
    CheckSummary {
        ok: v.ok,
        kind: kind_name(v.kind),
        failures: v.failures.clone(),
        notes: v.notes.clone(),
        version: v.version.clone(),
        changes: v.changes.iter().map(|&(a, b, region)| Change { from: format!("{a:#010x}"), to: format!("{b:#010x}"), region }).collect(),
        boot: v.boot.map(|b| format!("{b:#010x}")),
        boot_model: boot_model(v.boot),
        file_name: file_name.to_owned(),
        file_size: file.len(),
        token: format!("{sha}:{}", choice.key()),
        sha256: sha,
        backup: match choice {
            BackupChoice::Backup { id } => Some(id.clone()),
            BackupChoice::None { .. } => None,
        },
        no_backup: matches!(choice, BackupChoice::None { .. }),
    }
}

/// Check `file` against a backup (already loaded and checked) or, without one, the model chosen.
pub fn check_bytes(file_name: &str, file: Vec<u8>, against: &Against, choice: &BackupChoice, restore: bool) -> CheckSummary {
    let boot = match against {
        Against::Backup(b) => gate::boot_source(b),
        Against::Model(m) => Some(*m),
    };
    let refused = |why: String, file: &[u8]| {
        let v = Verdict { ok: false, kind: GateKind::Unknown, failures: vec![why], notes: vec![], version: None, boot, predicted: vec![], changes: vec![] };
        summarize(&v, file_name, file, choice)
    };
    match DfuFile::parse(file.clone()) {
        Err(e) => refused(e, &file),
        Ok(f) => {
            let v = match against {
                Against::Backup(b) => gate::check(&f, b),
                Against::Model(m) => gate::check_unbacked(&f, *m),
            };
            if restore && v.ok && v.kind != GateKind::Restore {
                return refused("the restore file did not check as a restore of this backup".into(), &file);
            }
            summarize(&v, file_name, &file, choice)
        }
    }
}

pub fn check(store: &BackupStore, source: &Source, choice: &BackupChoice) -> Result<CheckSummary, String> {
    if matches!(source, Source::Restore) && matches!(choice, BackupChoice::None { .. }) {
        return Err(RESTORE_NEEDS_BACKUP.into());
    }
    let against = resolve(store, choice)?;
    let (name, bytes) = source_bytes(source, &against)?;
    Ok(check_bytes(&name, bytes, &against, choice, matches!(source, Source::Restore)))
}

// ───────────────────────────── finding firmware files ─────────────────────────────

/// An update file found in one of the folders the Manager looks in (the Firmware folder, Downloads).
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FoundFile {
    pub path: String,
    pub name: String,
    /// Which of the folders ("Firmware folder", "Downloads").
    pub folder: String,
    pub size: u64,
    pub modified_ms: u64,
    /// What it is, for people: "Open Stomp 0.9.0 build 66", "SORAN's official firmware V1.1.1", ...
    pub what: String,
    /// The pedal model it is laid out for; None: every model (the official file) or unknown.
    pub model: Option<&'static str>,
    pub official: bool,
}

/// What an update file holds, from its contents: None when it isn't one ("NUX DFU" header).
pub fn describe(bytes: &[u8]) -> Option<(String, Option<&'static str>, bool)> {
    if bytes.len() < 8 || &bytes[..7] != b"NUX DFU" {
        return None;
    }
    if hex(&sha256(bytes)) == gate::OFFICIAL_SHA256 {
        return Some(("SORAN's official firmware V1.1.1 (every model)".into(), None, true));
    }
    let Ok(f) = DfuFile::parse(bytes.to_vec()) else { return Some(("An update file that can't be read".into(), None, false)) };
    let img = f.image();
    // build 68 on: one file for every model, the app at 0x60040000 and the same again at 0x60080000 (the gate checks
    // the rest); before, one file per model, with the app in only one of them (the gate refuses those)
    for at in [0usize, 0x40000] {
        if img.len() >= at + 64 && &img[at + 28..at + 32] == b"OSFW" {
            let v = gate::app_version(&img[at..]).map_or_else(|| "Open Stomp (an early build)".into(), |v| format!("Open Stomp {v}"));
            let every = img.len() >= 0x80000 && img[..0x40000] == img[0x40000..0x80000];
            return Some((if every { format!("{v} (every model)") } else { format!("{v} (an older one-model file: use build 68 or newer)") }, None, false));
        }
    }
    Some(("An update file (not Open Stomp, not SORAN's official one)".into(), None, false))
}

/// Every update file directly in `folders` (name, path; not their subfolders), newest first. Files that aren't update
/// files, hidden files and anything too big are skipped; a folder that isn't there is no error.
pub fn find_firmware(folders: &[(String, PathBuf)]) -> Vec<FoundFile> {
    let mut out = Vec::new();
    for (folder, dir) in folders {
        let Ok(rd) = fs::read_dir(dir) else { continue };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || !name.to_ascii_lowercase().ends_with(".bin") {
                continue;
            }
            let Ok(md) = e.metadata() else { continue };
            if !md.is_file() || md.len() < dfu::HEADER_LEN as u64 || md.len() > MAX_FILE {
                continue;
            }
            // the header first: most .bin files in Downloads are something else, and aren't read whole
            let mut head = [0u8; 8];
            let Ok(mut fh) = fs::File::open(e.path()) else { continue };
            if io::Read::read_exact(&mut fh, &mut head).is_err() || &head[..7] != b"NUX DFU" {
                continue;
            }
            let Ok(bytes) = fs::read(e.path()) else { continue };
            let Some((what, model, official)) = describe(&bytes) else { continue };
            let modified_ms = md.modified().ok().and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as u64);
            out.push(FoundFile { path: e.path().to_string_lossy().into_owned(), name, folder: folder.clone(), size: md.len(), modified_ms, what, model, official });
        }
    }
    out.sort_by(|a, b| b.modified_ms.cmp(&a.modified_ms).then(a.name.cmp(&b.name)));
    out
}

// ───────────────────────────── the update-mode device ─────────────────────────────

/// The update-mode devices (USB 9527:C157): found by an id, opened for one job at a time.
pub trait UpdateBus: Send {
    fn scan(&mut self) -> Vec<String>;
    fn open(&mut self, id: &str) -> io::Result<Box<dyn UpdatePort>>;
}

/// What the Install page shows about update mode (`install-device`).
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(tag = "state", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum DeviceStatus {
    /// Not being looked for (the page is closed).
    Idle,
    None,
    /// One pedal in update mode; its loader's version, if it answered.
    One { loader: Option<String> },
    /// More than one: refused (which one would be flashed?).
    Several { count: usize },
    Denied { text: String },
    Error { text: String },
    /// Being flashed: not looked at.
    Busy,
}

#[cfg(target_os = "linux")]
pub const PERMISSION: &str = usb::hidraw::PERMISSION;
#[cfg(not(target_os = "linux"))]
pub const PERMISSION: &str = "No permission to open the pedal's update-mode device.";

fn open_error(e: &io::Error) -> String {
    if e.kind() == io::ErrorKind::PermissionDenied { PERMISSION.to_owned() } else { format!("Couldn't open the pedal in update mode: {e}") }
}

/// Look once. `known`: the device found last time and its status; a device already asked isn't asked again.
pub fn device_status(bus: &mut dyn UpdateBus, known: Option<(&str, &DeviceStatus)>) -> (Option<String>, DeviceStatus) {
    let ids = bus.scan();
    match ids.as_slice() {
        [] => (None, DeviceStatus::None),
        [id] => {
            if let Some((k, s @ DeviceStatus::One { .. })) = known
                && k == id
            {
                return (Some(id.clone()), s.clone());
            }
            let status = match bus.open(id) {
                Ok(mut port) => match usb::query(port.as_mut()) {
                    Ok(loader) => DeviceStatus::One { loader },
                    Err(e) => DeviceStatus::Error { text: format!("The pedal in update mode didn't answer: {e}") },
                },
                Err(e) if e.kind() == io::ErrorKind::PermissionDenied => DeviceStatus::Denied { text: PERMISSION.to_owned() },
                Err(e) => DeviceStatus::Error { text: open_error(&e) },
            };
            (Some(id.clone()), status)
        }
        _ => (None, DeviceStatus::Several { count: ids.len() }),
    }
}

#[cfg(target_os = "linux")]
pub struct SystemBus;

#[cfg(target_os = "linux")]
impl UpdateBus for SystemBus {
    fn scan(&mut self) -> Vec<String> {
        usb::hidraw::find().into_iter().map(|p| p.display().to_string()).collect()
    }
    fn open(&mut self, id: &str) -> io::Result<Box<dyn UpdatePort>> {
        Ok(Box::new(usb::hidraw::Port::open(&PathBuf::from(id))?))
    }
}

/// macOS / Windows: hidapi. The loader has no report IDs, so each 64-byte report goes out as 65 bytes starting with
/// report ID 0.
#[cfg(not(target_os = "linux"))]
pub struct SystemBus;

#[cfg(not(target_os = "linux"))]
fn hid_err(e: hidapi::HidError) -> io::Error {
    io::Error::other(e.to_string())
}

#[cfg(not(target_os = "linux"))]
struct HidPort(hidapi::HidDevice);

#[cfg(not(target_os = "linux"))]
impl UpdatePort for HidPort {
    fn write_report(&mut self, report: &[u8; dfu::REPORT]) -> io::Result<()> {
        let mut b = [0u8; dfu::REPORT + 1];
        b[1..].copy_from_slice(report);
        let n = self.0.write(&b).map_err(hid_err)?;
        // (Windows counts the report ID, macOS may not)
        if n < dfu::REPORT {
            return Err(io::Error::other(format!("short write ({n} bytes)")));
        }
        Ok(())
    }
    fn read_report(&mut self, timeout: Duration) -> io::Result<Option<Vec<u8>>> {
        let mut b = vec![0u8; 64];
        let n = self.0.read_timeout(&mut b, timeout.as_millis().min(i32::MAX as u128) as i32).map_err(hid_err)?;
        if n == 0 {
            return Ok(None);
        }
        b.truncate(n);
        Ok(Some(b))
    }
}

#[cfg(not(target_os = "linux"))]
impl UpdateBus for SystemBus {
    fn scan(&mut self) -> Vec<String> {
        let Ok(api) = hidapi::HidApi::new() else { return Vec::new() };
        let mut ids: Vec<String> = api
            .device_list()
            .filter(|d| d.vendor_id() == dfu::VID && d.product_id() == dfu::PID)
            .map(|d| d.path().to_string_lossy().into_owned())
            .collect();
        ids.sort();
        ids.dedup();
        ids
    }
    fn open(&mut self, id: &str) -> io::Result<Box<dyn UpdatePort>> {
        let api = hidapi::HidApi::new().map_err(hid_err)?;
        let path = std::ffi::CString::new(id).map_err(io::Error::other)?;
        let dev = api.open_path(&path).map_err(hid_err)?;
        Ok(Box::new(HidPort(dev)))
    }
}

// ───────────────────────────── flashing ─────────────────────────────

/// What a flash needs, all taken again on this side: the file, the backup (or the model, without one), and the token
/// the page was shown.
pub struct FlashRequest {
    pub file: Vec<u8>,
    pub against: Against,
    pub choice: BackupChoice,
    pub token: String,
    /// A restore from the backup: it must check as one.
    pub restore: bool,
}

#[derive(Debug)]
pub enum FlashError {
    /// Refused before anything was sent to the pedal.
    Refused(String),
    /// Stopped part way: the pedal holds a half-written app (see `usb::RECOVERY`).
    Stopped { at: usize, total: usize, error: String },
}

/// Compare the token, approve the file (the whole check again; without a backup, against the model chosen), find
/// exactly one update-mode device, and send the file. `started(records)` once the device is open, just before the
/// first record.
pub fn run_flash(
    bus: &mut dyn UpdateBus,
    req: &FlashRequest,
    started: &mut dyn FnMut(usize),
    progress: &mut dyn FnMut(usize, usize),
) -> Result<Duration, FlashError> {
    let model = match (&req.against, &req.choice) {
        (Against::Backup(_), BackupChoice::Backup { .. }) => None,
        (Against::Model(a), BackupChoice::None { boot }) if a == boot => Some(*a),
        _ => return Err(FlashError::Refused("The backup choice is inconsistent.".into())),
    };
    if req.restore && model.is_some() {
        return Err(FlashError::Refused(RESTORE_NEEDS_BACKUP.into()));
    }
    if token(&req.file, &req.choice) != req.token {
        return Err(FlashError::Refused("The file, the backup or the model is not the one that was checked. Check the file again.".into()));
    }
    let f = DfuFile::parse(req.file.clone()).map_err(FlashError::Refused)?;
    let approved = match &req.against {
        Against::Backup(b) => usb::approve(&f, b),
        Against::Model(m) => usb::approve_unbacked(&f, *m),
    };
    let ok = approved.map_err(|v| FlashError::Refused(format!("The file failed the check: {}", v.failures.join("; "))))?;
    if req.restore && ok.verdict.kind != GateKind::Restore {
        return Err(FlashError::Refused("The restore file did not check as a restore of this backup.".into()));
    }
    let ids = bus.scan();
    let id = match ids.as_slice() {
        [] => return Err(FlashError::Refused("No pedal in update mode was found.".into())),
        [one] => one.clone(),
        _ => return Err(FlashError::Refused(format!("{} pedals are in update mode: connect just one.", ids.len()))),
    };
    let mut port = bus.open(&id).map_err(|e| FlashError::Refused(open_error(&e)))?;
    started(f.records.len());
    usb::flash(port.as_mut(), &ok, progress).map_err(|s| FlashError::Stopped { at: s.at, total: s.total, error: s.error.to_string() })
}

/// The flash, as the `install-flash` event carries it.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct FlashJob {
    /// flashing, done, failed
    pub stage: &'static str,
    pub done: usize,
    pub total: usize,
    pub text: String,
    /// What to do now, when it stopped part way (`usb::RECOVERY`).
    pub recovery: Option<String>,
}

// ───────────────────────────── the app's side ─────────────────────────────

/// Everything the Install page needs on (re)opening.
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct InstallSnapshot {
    pub backup: Option<BackupJob>,
    pub flash: Option<FlashJob>,
    pub device: DeviceStatus,
    pub dir: String,
}

struct Shared {
    /// The long job running: "backup" or "flash".
    job: Mutex<Option<&'static str>>,
    cancel: AtomicBool,
    watching: AtomicBool,
    watcher: AtomicBool,
    /// The update-mode devices: held by the watcher for each look and by a flash for all of it.
    bus: Mutex<Box<dyn UpdateBus>>,
    backup: Mutex<Option<BackupJob>>,
    flash: Mutex<Option<FlashJob>>,
    device: Mutex<DeviceStatus>,
}

/// Frees the job slot when a job's thread ends, however it ends.
struct JobDone(Arc<Shared>);

impl Drop for JobDone {
    fn drop(&mut self) {
        *self.0.job.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

/// Kept in Tauri's state.
pub struct Install {
    app: AppHandle,
    store: Arc<BackupStore>,
    shared: Arc<Shared>,
}

static LEASES: AtomicU64 = AtomicU64::new(1);

/// A new lease number (the hub ignores sends and ends from an older lease).
pub fn next_lease_id() -> u64 {
    LEASES.fetch_add(1, Ordering::SeqCst)
}

impl Install {
    pub fn new(app: AppHandle, dir: PathBuf) -> Install {
        let shared = Arc::new(Shared {
            job: Mutex::new(None),
            cancel: AtomicBool::new(false),
            watching: AtomicBool::new(false),
            watcher: AtomicBool::new(false),
            bus: Mutex::new(Box::new(SystemBus)),
            backup: Mutex::new(None),
            flash: Mutex::new(None),
            device: Mutex::new(DeviceStatus::Idle),
        });
        Install { app, store: Arc::new(BackupStore::new(dir)), shared }
    }

    pub fn store(&self) -> &BackupStore {
        &self.store
    }

    pub fn snapshot(&self) -> InstallSnapshot {
        InstallSnapshot {
            backup: self.shared.backup.lock().unwrap().clone(),
            flash: self.shared.flash.lock().unwrap().clone(),
            device: self.shared.device.lock().unwrap().clone(),
            dir: self.store.dir.display().to_string(),
        }
    }

    fn claim(&self, what: &'static str) -> Result<(), String> {
        let mut job = self.shared.job.lock().unwrap();
        match *job {
            Some("backup") => Err("A backup is being read: wait for it or cancel it.".into()),
            Some(_) => Err("The pedal is being flashed.".into()),
            None => {
                *job = Some(what);
                Ok(())
            }
        }
    }

    /// Start reading a backup through `link` (lent by the hub, which checked the connection).
    pub fn start_backup(&self, mut link: LeasedLink, pedal: PedalInfo) -> Result<(), String> {
        if pedal.firmware.as_deref().is_none_or(str::is_empty) {
            return Err("Wait until the pedal has said which firmware it runs.".into());
        }
        self.claim("backup")?;
        self.shared.cancel.store(false, Ordering::SeqCst);
        let (app, shared, store) = (self.app.clone(), self.shared.clone(), self.store.clone());
        let started_ms = crate::now_ms();
        let emit = move |shared: &Shared, job: BackupJob| {
            *shared.backup.lock().unwrap() = Some(job.clone());
            let _ = app.emit("install-backup", job);
        };
        std::thread::Builder::new()
            .name("install-backup".into())
            .spawn(move || {
                let _done = JobDone(shared.clone());
                let mut last = 0usize;
                let result = run_backup(&mut link, &pedal, &store, &shared.cancel, &mut |stage, done, total| {
                    // (the crate reports every 256 chunks; that's often enough)
                    last = done;
                    let text = match stage {
                        "probing" => "Asking the pedal which model it is…".to_owned(),
                        "reading" => format!("Reading the pedal's memory: {}%", done * 100 / total.max(1)),
                        _ => "Checking and saving the backup…".to_owned(),
                    };
                    emit(&shared, BackupJob { stage, done, total, text, backup: None, started_ms });
                });
                drop(link); // gives the MIDI link back to the hub
                let job = match result {
                    Ok(b) => BackupJob { stage: "done", done: 1, total: 1, text: format!("Saved {}.", b.file), backup: Some(b), started_ms },
                    Err(flash_backup::Error::Cancelled) => BackupJob { stage: "cancelled", done: last, total: 0, text: "Backup cancelled; nothing was saved.".into(), backup: None, started_ms },
                    Err(e) => BackupJob { stage: "failed", done: last, total: 0, text: format!("The backup failed: {e}. Nothing was saved."), backup: None, started_ms },
                };
                emit(&shared, job);
            })
            .map_err(|e| {
                *self.shared.job.lock().unwrap() = None;
                e.to_string()
            })?;
        Ok(())
    }

    pub fn cancel_backup(&self) {
        if *self.shared.job.lock().unwrap() == Some("backup") {
            self.shared.cancel.store(true, Ordering::SeqCst);
        }
    }

    /// Forget a finished job's outcome (the page started over).
    pub fn dismiss(&self) {
        let job = *self.shared.job.lock().unwrap();
        if job != Some("backup") {
            *self.shared.backup.lock().unwrap() = None;
        }
        if job != Some("flash") {
            *self.shared.flash.lock().unwrap() = None;
        }
    }

    /// Look for the update-mode device every half second while `on` (the Install page is open).
    pub fn watch(&self, on: bool) {
        self.shared.watching.store(on, Ordering::SeqCst);
        if !on || self.shared.watcher.swap(true, Ordering::SeqCst) {
            return;
        }
        let (app, shared) = (self.app.clone(), self.shared.clone());
        let spawned = std::thread::Builder::new().name("install-watch".into()).spawn(move || {
            let mut known: Option<(String, DeviceStatus)> = None;
            while shared.watching.load(Ordering::SeqCst) {
                // a flash holds the bus: say so and leave the device alone
                let status = match shared.bus.try_lock() {
                    Ok(mut bus) => {
                        let (id, s) = device_status(bus.as_mut(), known.as_ref().map(|(i, s)| (i.as_str(), s)));
                        known = id.map(|i| (i, s.clone()));
                        s
                    }
                    Err(_) => DeviceStatus::Busy,
                };
                set_device(&app, &shared, status);
                std::thread::sleep(WATCH_EVERY);
            }
            set_device(&app, &shared, DeviceStatus::Idle);
            shared.watcher.store(false, Ordering::SeqCst);
            // (watch(true) may have come between the loop's end and here)
            if shared.watching.load(Ordering::SeqCst) {
                let _ = app.emit("install-device", DeviceStatus::Idle);
            }
        });
        if spawned.is_err() {
            self.shared.watcher.store(false, Ordering::SeqCst);
        }
    }

    /// Check the token and the file on this side, then flash on a thread. Returns once the device is open and the
    /// first record about to go (Ok), or with why nothing was sent (Err); progress and the outcome come as
    /// `install-flash` events.
    pub fn flash(&self, source: Source, choice: BackupChoice, token: String) -> Result<(), String> {
        let restore = matches!(source, Source::Restore);
        if restore && matches!(choice, BackupChoice::None { .. }) {
            return Err(RESTORE_NEEDS_BACKUP.into());
        }
        let against = resolve(&self.store, &choice)?;
        let (name, file) = source_bytes(&source, &against)?;
        self.claim("flash")?;
        let req = FlashRequest { file, against, choice, token, restore };
        let (app, shared) = (self.app.clone(), self.shared.clone());
        let (tx, rx) = mpsc::channel::<Result<(), String>>();
        let spawned = std::thread::Builder::new().name("install-flash".into()).spawn(move || {
            let _done = JobDone(shared.clone());
            let emit = |job: FlashJob| {
                *shared.flash.lock().unwrap() = Some(job.clone());
                let _ = app.emit("install-flash", job);
            };
            let result = {
                // nothing else opens the update-mode device until this is done
                let mut bus = shared.bus.lock().unwrap_or_else(|e| e.into_inner());
                set_device(&app, &shared, DeviceStatus::Busy);
                run_flash(
                    bus.as_mut(),
                    &req,
                    &mut |total| {
                        emit(FlashJob { stage: "flashing", done: 0, total, text: format!("Writing {name}…"), recovery: None });
                        let _ = tx.send(Ok(()));
                    },
                    &mut |done, total| emit(FlashJob { stage: "flashing", done, total, text: format!("Writing {name}…"), recovery: None }),
                )
            };
            match result {
                Ok(t) => emit(FlashJob {
                    stage: "done",
                    done: 1,
                    total: 1,
                    text: format!("Done in {} s. Power-cycle the pedal normally (off, then on, without holding anything).", t.as_secs().max(1)),
                    recovery: None,
                }),
                Err(FlashError::Refused(why)) => {
                    let _ = tx.send(Err(why));
                }
                Err(FlashError::Stopped { at, total, error }) => emit(FlashJob {
                    stage: "failed",
                    done: at,
                    total,
                    text: format!("The update stopped at record {} of {total}: {error}", at + 1),
                    recovery: Some(usb::RECOVERY.to_owned()),
                }),
            }
        });
        if let Err(e) = spawned {
            *self.shared.job.lock().unwrap() = None;
            return Err(e.to_string());
        }
        rx.recv().unwrap_or_else(|_| Err("The flash stopped before it started.".into()))
    }
}

fn set_device(app: &AppHandle, shared: &Shared, status: DeviceStatus) {
    let mut d = shared.device.lock().unwrap();
    if *d != status {
        *d = status.clone();
        let _ = app.emit("install-device", status);
    }
}

/// `flashcrc <off> <len> <crc>` (firmware build 66 on): the CRC, if `line` answers for (off, len).
pub fn parse_flashcrc(line: &str, off: u32, len: u32) -> Option<u32> {
    let mut w = line.split_whitespace();
    (w.next()? == "flashcrc" && w.next()?.parse::<u32>().ok()? == off && w.next()?.parse::<u32>().ok()? == len)
        .then_some(())
        .and_then(|_| u32::from_str_radix(w.next()?, 16).ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use open_stomp::midi::{Cmd, Dir, Msg, frame};
    use open_stomp::pack::{pack, unpack};
    use open_stomp_flash::dfu::{FLASH_BASE, FLASH_SIZE, LOADER, LOADER_LEN, STAGING, off};
    use open_stomp_flash::sim::Sim;
    use std::sync::atomic::AtomicUsize;

    fn tempdir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("osm-install-test-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn put(b: &mut [u8], at: usize, v: u32) {
        b[at..at + 4].copy_from_slice(&v.to_le_bytes());
    }

    const IVT: [u8; 8] = [0xD1, 0x00, 0x20, 0x41, 0x00, 0x20, 0x00, 0x60];

    /// A 16 MB flash that passes the crate's sanity check: the boot image's IVT, a boot program naming `boot`, a
    /// loader with its staged copy, and a stock-like app in both slots.
    fn unit(boot: u32) -> Vec<u8> {
        let mut f = vec![0xFFu8; FLASH_SIZE];
        f[..4].copy_from_slice(b"FCFB");
        f[0x1000..0x1008].copy_from_slice(&IVT);
        put(&mut f, 0x2000, boot);
        for i in 0..LOADER_LEN {
            let b = (i * 7 + 3) as u8;
            f[off(LOADER) + i] = b;
            f[off(STAGING) + i] = b;
        }
        f[off(dfu::APP_BASE)..off(dfu::APP_BASE) + 0x80000].fill(0x5A);
        for at in [dfu::APP_BASE, dfu::APP_BASE + 0x40000] {
            put(&mut f, off(at), 0x2002_0000);
            put(&mut f, off(at) + 4, 0x201);
        }
        f[0x10000..0x10010].copy_from_slice(if boot == dfu::APP_BASE { b"BOOT JME=1 unit7" } else { b"BOOT JME=3 unit7" });
        f
    }

    /// An Open Stomp update for a Dual Stomp / Lite unit (mkupdate.py solo's layout: app, then its fonts at +256 KB).
    fn open_stomp_file() -> Vec<u8> {
        let size = 0x8000;
        let mut app: Vec<u8> = (0..size).map(|i| (i * 13) as u8).collect();
        put(&mut app, 0, 0x2002_0000);
        put(&mut app, 4, 0x101);
        put(&mut app, 28, 0x5746_534F); // OSFW
        put(&mut app, 32, size as u32);
        put(&mut app, 36, 0);
        put(&mut app, 40, 0x0000_0900); // 0.9.0
        put(&mut app, 44, 0x0000_0123);
        put(&mut app, 52, 65);
        let crc = crc32(&app);
        put(&mut app, 36, crc);
        let rsize = 0x3000;
        let mut res: Vec<u8> = (0..rsize).map(|i| (i * 31) as u8).collect();
        put(&mut res, 0, 0x5352_534F); // OSRS
        put(&mut res, 4, rsize as u32);
        put(&mut res, 8, 0);
        put(&mut res, 12, crc);
        let rcrc = crc32(&res);
        put(&mut res, 8, rcrc);
        let mut w = vec![0xFFu8; 0xC0000]; // (mkupdate solo, build 68 on: the app in both slots, the fonts after)
        w[..app.len()].copy_from_slice(&app);
        w[0x40000..0x40000 + app.len()].copy_from_slice(&app);
        w[0x80000..0x80000 + res.len()].copy_from_slice(&res);
        dfu::build_file(&w, &dfu::notes_text("test"))
    }

    // ── the lent MIDI link ──

    /// The stock firmware's chunk read on a flash image (as the crate's own test pedal): reads at buffer `base` +
    /// offset; a read below flash would crash the pedal (recorded).
    struct FakePedal {
        flash: Vec<u8>,
        base: u32,
        crashed: bool,
    }

    impl FakePedal {
        fn answer(&mut self, msg: &[u8]) -> Option<Vec<u8>> {
            let Msg::Nep { payload, .. } = Msg::parse(msg) else { return None };
            let h = unpack(&payload);
            let offset = u32::from_le_bytes(h[4..8].try_into().unwrap());
            let total = u32::from_le_bytes(h[8..12].try_into().unwrap());
            let addr = self.base.wrapping_add(offset);
            if !(FLASH_BASE..FLASH_BASE + FLASH_SIZE as u32).contains(&addr) {
                self.crashed = true;
                return None;
            }
            let n = flash_backup::STEP.min(total - offset) as usize;
            let a = off(addr);
            let mut raw = h[..12].to_vec();
            raw.extend_from_slice(&self.flash[a..(a + n).min(FLASH_SIZE)]);
            Some(frame(Cmd::UserAmp, Dir::Reply, &pack(&raw)))
        }
    }

    enum HubMsg {
        Send(u64, Vec<u8>),
        End(u64),
    }

    /// The hub's side of a lease, as hub.rs runs it, with a fake pedal behind it: sends of the current lease reach the
    /// pedal, its replies (and some unrelated chatter) go through [`Lease::route`].
    fn fake_hub(pedal: FakePedal, id: u64) -> (LeasedLink, std::thread::JoinHandle<(FakePedal, usize, bool)>) {
        let (lease, rx) = Lease::new(id, "SORAN Dual Stomp".into());
        let (tx, hub_rx) = mpsc::channel::<HubMsg>();
        let (send_tx, end_tx) = (tx.clone(), tx);
        let link = LeasedLink::new(
            Box::new(move |b| {
                let _ = send_tx.send(HubMsg::Send(id, b));
            }),
            rx,
            Box::new(move || {
                let _ = end_tx.send(HubMsg::End(id));
            }),
        );
        let hub = std::thread::spawn(move || {
            let mut pedal = pedal;
            let lease = Some(lease);
            let (mut stray, mut sends) = (0usize, 0usize);
            let mut ended = false;
            while let Ok(m) = hub_rx.recv() {
                match m {
                    HubMsg::Send(i, bytes) => {
                        let Some(l) = lease.as_ref().filter(|l| l.id == i) else { stray += 1; continue };
                        assert_eq!(l.route(&Update::Message { at: SystemTime::now(), origin: Origin::Host, bytes: bytes.clone() }), Route::Consumed);
                        // the pedal also says other things now and then (a knob turned): the read must skip them
                        sends += 1;
                        if sends % 997 == 0 {
                            l.route(&Update::Message { at: SystemTime::now(), origin: Origin::Pedal, bytes: vec![0xB0, 0x07, 0x40] });
                        }
                        if let Some(reply) = pedal.answer(&bytes) {
                            assert_eq!(l.route(&Update::Message { at: SystemTime::now(), origin: Origin::Pedal, bytes: reply }), Route::Consumed);
                        }
                    }
                    HubMsg::End(i) => {
                        if lease.as_ref().is_some_and(|l| l.id == i) {
                            ended = true;
                            break;
                        }
                    }
                }
            }
            (pedal, stray, ended)
        });
        (link, hub)
    }

    #[test]
    fn firmware_files_are_found_and_told_apart() {
        let dir = std::env::temp_dir().join(format!("os-find-{}", std::process::id()));
        let (fw, dl) = (dir.join("Firmware"), dir.join("Downloads"));
        fs::create_dir_all(&fw).unwrap();
        fs::create_dir_all(&dl).unwrap();
        // an Open Stomp app (OSFW at word 7, version 0.9.0 build 66 in words 10 / 13) in the slots given
        let os_image = |slots: &[usize]| {
            let mut w = vec![0xFFu8; 0xC0000];
            for &at in slots {
                w[at + 28..at + 32].copy_from_slice(b"OSFW");
                w[at + 40..at + 44].copy_from_slice(&0x0000_0900u32.to_le_bytes());
                w[at + 44..at + 48].copy_from_slice(&0x0000_0123u32.to_le_bytes());
                w[at + 52..at + 56].copy_from_slice(&66u32.to_le_bytes());
            }
            dfu::build_file(&w, b"")
        };
        fs::write(fw.join("open-stomp.bin"), os_image(&[0, 0x40000])).unwrap();
        fs::write(dl.join("open-stomp-tiny.BIN"), os_image(&[0x40000])).unwrap();
        fs::write(dl.join("other.bin"), dfu::build_file(&[0u8; 0x200], b"")).unwrap();
        fs::write(dl.join("photo.bin"), vec![1u8; 5000]).unwrap(); // not an update file
        fs::write(dl.join(".hidden.bin"), os_image(&[0, 0x40000])).unwrap();
        fs::write(dl.join("notes.txt"), b"NUX DFU").unwrap();
        let found = find_firmware(&[("Firmware folder".into(), fw.clone()), ("Downloads".into(), dl.clone()), ("Gone".into(), dir.join("nope"))]);
        let mut by: Vec<(String, String, Option<&str>, String)> = found.iter().map(|f| (f.name.clone(), f.what.clone(), f.model, f.folder.clone())).collect();
        by.sort();
        assert_eq!(
            by,
            vec![
                ("open-stomp-tiny.BIN".into(), "Open Stomp 0.9.0 build 66 (an older one-model file: use build 68 or newer)".into(), None, "Downloads".into()),
                ("open-stomp.bin".into(), "Open Stomp 0.9.0 build 66 (every model)".into(), None, "Firmware folder".into()),
                ("other.bin".into(), "An update file (not Open Stomp, not SORAN's official one)".into(), None, "Downloads".into()),
            ]
        );
        assert!(found.iter().all(|f| !f.official));
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_unit_config_names_the_model() {
        let mut f = vec![0xFFu8; 0x20000];
        for (n, want) in [(b'1', "Dual Stomp"), (b'2', "Dual Stomp Lite"), (b'3', "Tiny Stomp")] {
            f[0x10000..0x1000A].copy_from_slice(b"BOOT JME=0");
            f[0x10009] = n;
            assert_eq!(unit_model(&f), Some(want));
        }
        f[0x10009] = b'7';
        assert_eq!(unit_model(&f), None);
        assert_eq!(unit_model(&f[..100]), None);
    }

    #[test]
    fn a_backup_reads_the_whole_flash_through_the_lent_link_and_is_saved() {
        let dir = tempdir("lease");
        let store = BackupStore::new(dir.clone());
        for (base, boot, product) in [(0x2002_3B2C, dfu::APP_BASE, Some("Dual Stomp")), (0x2002_30A8, dfu::APP_BASE + 0x40000, None)] {
            let flash = unit(boot);
            let (mut link, hub) = fake_hub(FakePedal { flash: flash.clone(), base, crashed: false }, 7);
            let pedal = PedalInfo { firmware: Some("V1.1.1".into()), product: product.map(Into::into) };
            let mut stages = Vec::new();
            let b = run_backup(&mut link, &pedal, &store, &AtomicBool::new(false), &mut |s, _, _| {
                if stages.last() != Some(&s) {
                    stages.push(s)
                }
            })
            .unwrap_or_else(|e| panic!("{e}"));
            drop(link);
            let (p, _, ended) = hub.join().unwrap();
            assert!(!p.crashed && ended, "the read went below flash, or the lease wasn't given back");
            assert_eq!(stages, ["probing", "reading", "saving"]);
            let (info, data) = store.load(&b.id).unwrap();
            assert!(data == flash, "the saved backup differs from the pedal's flash");
            assert_eq!(info.meta.unwrap().boot, Some(format!("{boot:#010x}")));
            if product.is_none() {
                assert!(b.id.starts_with("tiny-stomp-"), "{}", b.id);
                assert_eq!(info.boot_model, Some("Tiny Stomp"));
            } else {
                assert!(b.id.starts_with("dual-stomp-"), "{}", b.id);
            }
        }
        assert_eq!(store.list().len(), 2);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_backup_on_other_stock_firmware_searches_for_its_buffer() {
        // (the Strich Master Tone runs V1.1.0: its buffer may be anywhere, here between V1.1.1's two)
        let dir = tempdir("other-fw");
        let store = BackupStore::new(dir.clone());
        let flash = unit(dfu::APP_BASE);
        let (mut link, hub) = fake_hub(FakePedal { flash: flash.clone(), base: 0x2002_3412, crashed: false }, 11);
        let pedal = PedalInfo { firmware: Some("V1.1.0".into()), product: Some("Dual Stomp Lite".into()) };
        let b = run_backup(&mut link, &pedal, &store, &AtomicBool::new(false), &mut |_, _, _| {}).unwrap_or_else(|e| panic!("{e}"));
        drop(link);
        let (p, _, ended) = hub.join().unwrap();
        assert!(!p.crashed && ended, "the search or the read went below flash");
        let (info, data) = store.load(&b.id).unwrap();
        assert!(data == flash);
        assert_eq!(info.meta.unwrap().firmware.as_deref(), Some("V1.1.0"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_backup_waits_for_the_firmware_version_and_cancel_saves_nothing() {
        let dir = tempdir("refuse");
        let store = BackupStore::new(dir.clone());
        let (mut link, hub) = fake_hub(FakePedal { flash: unit(dfu::APP_BASE), base: 0x2002_3B2C, crashed: false }, 3);
        let pedal = PedalInfo { firmware: None, product: None };
        let r = run_backup(&mut link, &pedal, &store, &AtomicBool::new(false), &mut |_, _, _| {});
        assert!(matches!(r, Err(flash_backup::Error::Firmware(_))));
        // cancelled part way
        let pedal = PedalInfo { firmware: Some("V1.1.1".into()), product: None };
        let cancel = AtomicBool::new(false);
        let r = run_backup(&mut link, &pedal, &store, &cancel, &mut |_, done, _| {
            if done > 2000 {
                cancel.store(true, Ordering::SeqCst)
            }
        });
        assert!(matches!(r, Err(flash_backup::Error::Cancelled)));
        drop(link);
        let (_, stray, _) = hub.join().unwrap();
        assert_eq!(stray, 0);
        assert!(store.list().is_empty() && fs::read_dir(&dir).unwrap().count() == 0);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn the_lease_ends_when_the_connection_changes_and_its_link_then_fails_fast() {
        let (lease, rx) = Lease::new(1, "SORAN Dual Stomp".into());
        let msg = |origin| Update::Message { at: SystemTime::now(), origin, bytes: vec![0xF0, 0xF7] };
        assert_eq!(lease.route(&msg(Origin::Pedal)), Route::Consumed);
        assert_eq!(lease.route(&msg(Origin::Host)), Route::Consumed);
        assert_eq!(lease.route(&Update::Sync { done: 0, total: 0 }), Route::Pass);
        assert_eq!(lease.route(&Update::Status(Status::Connected { port: "SORAN Dual Stomp".into(), output: true })), Route::Pass);
        assert_eq!(lease.route(&Update::Status(Status::Connected { port: "Other".into(), output: true })), Route::End);
        assert_eq!(lease.route(&Update::Status(Status::Disconnected)), Route::End);
        assert_eq!(lease.route(&Update::Reset), Route::End);
        let ended = Arc::new(AtomicBool::new(false));
        let e = ended.clone();
        let mut link = LeasedLink::new(Box::new(|_| {}), rx, Box::new(move || e.store(true, Ordering::SeqCst)));
        assert_eq!(link.recv(Duration::ZERO), Some(vec![0xF0, 0xF7]));
        drop(lease); // the hub ended it
        let t = std::time::Instant::now();
        assert_eq!(link.recv(Duration::from_secs(5)), None);
        assert!(t.elapsed() < Duration::from_secs(1));
        // and a probe on a dead link gives up without hanging
        assert!(matches!(flash_backup::probe(&mut link, "V1.1.1"), Err(flash_backup::Error::UnknownUnit)));
        drop(link);
        assert!(ended.load(Ordering::SeqCst));
    }

    // ── backups on disk ──

    #[test]
    fn backups_are_named_by_model_and_minute_and_never_overwritten() {
        let dir = tempdir("store");
        let store = BackupStore::new(dir.clone());
        let flash = unit(dfu::APP_BASE);
        let now: DateTime<Local> = DateTime::parse_from_rfc3339("2026-12-10T14:07:00+01:00").unwrap().into();
        let a = store.save("Dual Stomp Lite", Some("Dual Stomp Lite"), "V1.1.1", "Dual Stomp / Dual Stomp Lite", &flash, now).unwrap();
        let mut other = flash.clone();
        other[0x10005] ^= 1;
        let b = store.save("Dual Stomp Lite", None, "V1.1.1", "Dual Stomp / Dual Stomp Lite", &other, now).unwrap();
        assert_eq!(a.id, format!("dual-stomp-lite-{}", now.format("%Y-%m-%d-%H%M")));
        assert_eq!(b.id, format!("{}-2", a.id));
        // the first is untouched
        assert!(store.load(&a.id).unwrap().1 == flash);
        assert!(store.load(&b.id).unwrap().1 == other);
        // a stray .bin without a sidecar is listed as unusable, and its name isn't reused over it
        fs::write(dir.join(format!("{}-3.bin", a.id)), b"partial").unwrap();
        let c = store.save("Dual Stomp Lite", None, "V1.1.1", "x", &flash, now).unwrap();
        assert_eq!(c.id, format!("{}-4", a.id));
        assert_eq!(fs::read(dir.join(format!("{}-3.bin", a.id))).unwrap(), b"partial");
        let list = store.list();
        assert_eq!(list.iter().filter(|b| b.valid).count(), 3);
        let stray = list.iter().find(|b| b.id.ends_with("-3")).unwrap();
        assert!(!stray.valid && stray.problem.as_deref().unwrap().contains("not a 16 MB"));
        assert_eq!(list.last().unwrap().id, stray.id, "unusable ones come last");
        // the sidecar
        let meta: serde_json::Value = serde_json::from_str(&fs::read_to_string(dir.join(format!("{}.json", a.id))).unwrap()).unwrap();
        assert_eq!(meta["model"], "Dual Stomp Lite");
        assert_eq!(meta["firmware"], "V1.1.1");
        assert_eq!(meta["size"], FLASH_SIZE);
        assert_eq!(meta["sha256"], hex(&sha256(&flash)));
        assert_eq!(meta["crc32"], format!("{:08x}", crc32(&flash)));
        assert_eq!(meta["boot"], "0x60040000");
        assert_eq!(meta["source"], "manager");
        // a changed file is refused, as are odd ids
        let mut bad = flash.clone();
        bad[0x500000] ^= 1;
        fs::write(dir.join(format!("{}.bin", a.id)), &bad).unwrap();
        assert!(store.load(&a.id).unwrap_err().contains("not the file that was saved"));
        assert!(store.load("../x").is_err() && store.path(".hidden").is_err());
        // export: a copy, not the backup itself
        let dest = dir.join("copy.bin");
        store.export(&b.id, &dest).unwrap();
        assert!(fs::read(&dest).unwrap() == other);
        assert!(store.export(&b.id, &dir.join(format!("{}.bin", b.id))).is_err());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_backup_matches_a_pedal_by_its_boot_and_config_crcs() {
        let dir = tempdir("match");
        let store = BackupStore::new(dir.clone());
        let flash = unit(dfu::APP_BASE);
        let b = store.save("Dual Stomp", None, "V1.1.1", "x", &flash, Local::now()).unwrap();
        let crcs: Vec<(String, u32)> =
            ID_REGIONS.iter().map(|(n, at, len)| (n.to_string(), crc32(&flash[*at as usize..(*at + *len) as usize]))).collect();
        assert_eq!(matching(&store.list(), &crcs), vec![b.id.clone()]);
        let mut other = crcs.clone();
        other[1].1 ^= 1;
        assert!(matching(&store.list(), &other).is_empty());
        assert!(matching(&store.list(), &[]).is_empty());
        assert_eq!(parse_flashcrc("flashcrc 65536 65536 0a1b2c3d", 65536, 65536), Some(0x0a1b_2c3d));
        assert_eq!(parse_flashcrc("flashcrc 0 65536 0a1b2c3d", 65536, 65536), None);
        assert_eq!(parse_flashcrc("err unknown command", 0, 65536), None);
        let _ = fs::remove_dir_all(dir);
    }

    // ── checking ──

    #[test]
    fn a_check_summary_carries_the_verdict_but_not_the_prediction() {
        let backup = unit(dfu::APP_BASE);
        let choice = BackupChoice::Backup { id: "dual-stomp-x".into() };
        let s = check_bytes("open-stomp.bin", open_stomp_file(), &Against::Backup(backup.clone()), &choice, false);
        assert!(s.ok, "{:?}", s.failures);
        let j = serde_json::to_value(&s).unwrap();
        assert_eq!(j["kind"], "openStomp");
        assert_eq!(j["version"], "0.9.0 build 65");
        assert_eq!(j["bootModel"], "Dual Stomp / Dual Stomp Lite");
        assert_eq!(j["boot"], "0x60040000");
        assert_eq!(j["token"], format!("{}:backup-dual-stomp-x", j["sha256"].as_str().unwrap()));
        assert_eq!((j["backup"].as_str(), j["noBackup"].as_bool()), (Some("dual-stomp-x"), Some(false)));
        assert!(j["changes"].as_array().unwrap().iter().any(|c| c["region"].as_str().unwrap().contains("master")));
        assert!(j.get("predicted").is_none());
        assert!(j.to_string().len() < 8000, "the summary is small");
        // the same file on a Tiny Stomp: it passes too (one file for every model)
        let s = check_bytes("open-stomp.bin", open_stomp_file(), &Against::Backup(unit(dfu::APP_BASE + 0x40000)), &choice, false);
        assert!(s.ok && s.kind == "openStomp", "{:?}", s.failures);
        // not an update file at all
        let s = check_bytes("notes.txt", b"hello".to_vec(), &Against::Backup(backup.clone()), &choice, false);
        assert!(!s.ok && s.failures[0].contains("NUX DFU"));
        // a restore of this backup
        let s = check_bytes("r", dfu::restore_file(&backup), &Against::Backup(backup.clone()), &choice, true);
        assert!(s.ok && s.kind == "restore", "{:?}", s.failures);
    }

    #[test]
    fn sources_are_read_from_disk_or_built_from_the_backup() {
        let dir = tempdir("source");
        let backup = unit(dfu::APP_BASE);
        let p = dir.join("os.bin");
        fs::write(&p, open_stomp_file()).unwrap();
        let src: Source = serde_json::from_value(serde_json::json!({"type": "file", "path": p.display().to_string()})).unwrap();
        let against = Against::Backup(backup.clone());
        let (name, bytes) = source_bytes(&src, &against).unwrap();
        assert_eq!((name.as_str(), bytes.len()), ("os.bin", open_stomp_file().len()));
        let src: Source = serde_json::from_value(serde_json::json!({"type": "restore"})).unwrap();
        assert!(source_bytes(&src, &against).unwrap().1 == dfu::restore_file(&backup));
        // no restore without a backup
        assert!(source_bytes(&src, &Against::Model(dfu::APP_BASE)).unwrap_err().contains("needs a backup"));
        let _ = fs::remove_dir_all(dir);
    }

    // ── the update-mode device and flashing ──

    /// The update loader model behind a fake bus, counting what reaches it.
    struct SimPort {
        sim: Arc<Mutex<Sim>>,
        writes: Arc<AtomicUsize>,
        fail_after: Option<usize>,
    }

    impl UpdatePort for SimPort {
        fn write_report(&mut self, report: &[u8; dfu::REPORT]) -> io::Result<()> {
            let n = self.writes.fetch_add(1, Ordering::SeqCst);
            if self.fail_after.is_some_and(|f| n >= f) {
                return Err(io::Error::other("device gone"));
            }
            // the version query isn't a record: the loader model takes only records
            if report[0] == b'V' {
                return Ok(());
            }
            self.sim.lock().unwrap().write_report(report)
        }
        fn read_report(&mut self, _: Duration) -> io::Result<Option<Vec<u8>>> {
            Ok(None)
        }
    }

    struct FakeBus {
        devices: Vec<String>,
        sim: Arc<Mutex<Sim>>,
        writes: Arc<AtomicUsize>,
        opened: usize,
        deny: bool,
        fail_after: Option<usize>,
    }

    impl FakeBus {
        fn new(devices: usize, flash: &[u8]) -> FakeBus {
            FakeBus {
                devices: (0..devices).map(|i| format!("/dev/hidraw{i}")).collect(),
                sim: Arc::new(Mutex::new(Sim::new(flash))),
                writes: Arc::new(AtomicUsize::new(0)),
                opened: 0,
                deny: false,
                fail_after: None,
            }
        }
    }

    impl UpdateBus for FakeBus {
        fn scan(&mut self) -> Vec<String> {
            self.devices.clone()
        }
        fn open(&mut self, _: &str) -> io::Result<Box<dyn UpdatePort>> {
            self.opened += 1;
            if self.deny {
                return Err(io::Error::from(io::ErrorKind::PermissionDenied));
            }
            Ok(Box::new(SimPort { sim: self.sim.clone(), writes: self.writes.clone(), fail_after: self.fail_after }))
        }
    }

    fn b1() -> BackupChoice {
        BackupChoice::Backup { id: "b1".into() }
    }

    fn request(file: Vec<u8>, backup: &[u8], restore: bool) -> FlashRequest {
        FlashRequest { token: token(&file, &b1()), file, against: Against::Backup(backup.to_vec()), choice: b1(), restore }
    }

    fn unbacked(file: Vec<u8>, boot: u32) -> FlashRequest {
        let choice = BackupChoice::None { boot };
        FlashRequest { token: token(&file, &choice), file, against: Against::Model(boot), choice, restore: false }
    }

    #[test]
    fn a_flash_reaches_the_flash_the_check_predicted() {
        let backup = unit(dfu::APP_BASE);
        for (file, restore) in [(open_stomp_file(), false), (dfu::restore_file(&backup), true)] {
            let predicted = gate::check(&DfuFile::parse(file.clone()).unwrap(), &backup).predicted;
            let mut bus = FakeBus::new(1, &backup);
            let req = request(file.clone(), &backup, restore);
            let (mut started, mut last) = (0, (0, 0));
            run_flash(&mut bus, &req, &mut |n| started = n, &mut |d, t| last = (d, t)).unwrap();
            let records = DfuFile::parse(file).unwrap().records.len();
            assert_eq!((started, last), (records, (records, records)));
            assert_eq!(bus.writes.load(Ordering::SeqCst), records * dfu::NREP);
            let sim = bus.sim.lock().unwrap();
            assert!(sim.flash == predicted, "the flash differs from the prediction");
            assert_eq!(sim.status, 2);
            assert!(sim.log.is_empty(), "{:?}", sim.log);
        }
    }

    #[test]
    fn nothing_reaches_the_device_unless_everything_holds() {
        let backup = unit(dfu::APP_BASE);
        let refused = |bus: &mut FakeBus, req: &FlashRequest| {
            let r = run_flash(bus, req, &mut |_| panic!("started"), &mut |_, _| panic!("progress"));
            assert_eq!(bus.writes.load(Ordering::SeqCst), 0, "something was sent");
            match r {
                Err(FlashError::Refused(why)) => why,
                other => panic!("{other:?}"),
            }
        };
        // the page's token names another file, or another backup
        let mut bus = FakeBus::new(1, &backup);
        let mut req = request(open_stomp_file(), &backup, false);
        req.token = token(&dfu::restore_file(&backup), &b1());
        assert!(refused(&mut bus, &req).contains("not the one that was checked"));
        req.token = token(&req.file, &BackupChoice::Backup { id: "b2".into() });
        assert!(refused(&mut bus, &req).contains("not the one that was checked"));
        assert_eq!(bus.opened, 0);
        // files that fail the check, with a token made for each all the same
        let mut bus = FakeBus::new(1, &backup);
        let why = refused(&mut bus, &request(open_stomp_file()[..1000].to_vec(), &backup, false));
        assert!(!why.is_empty());
        let mut f = open_stomp_file();
        let bina = 0x3BC;
        f[bina + 3 * dfu::REC + dfu::HDR + 5] ^= 1; // an app byte: CRC no longer holds
        assert!(refused(&mut bus, &request(f, &backup, false)).contains("failed the check"));
        // the Open Stomp file asked for as a restore
        assert!(refused(&mut bus, &request(open_stomp_file(), &backup, true)).contains("restore"));
        assert_eq!(bus.opened, 0);
        // devices: none, several, no permission
        let req = request(open_stomp_file(), &backup, false);
        assert!(refused(&mut FakeBus::new(0, &backup), &req).contains("No pedal"));
        let mut several = FakeBus::new(2, &backup);
        assert!(refused(&mut several, &req).contains("just one"));
        assert_eq!(several.opened, 0);
        let mut denied = FakeBus::new(1, &backup);
        denied.deny = true;
        assert_eq!(refused(&mut denied, &req), PERMISSION);
    }

    /// What a pedal nobody backed up holds, as far as the check is concerned: blank flash, the boot program's literal.
    fn stand_in(boot: u32) -> Vec<u8> {
        let mut f = vec![0xFFu8; FLASH_SIZE];
        put(&mut f, 0x2000, boot);
        f
    }

    #[test]
    fn without_a_backup_only_the_model_chosen_is_checked_and_never_a_restore() {
        let dual = BackupChoice::None { boot: dfu::APP_BASE };
        let tiny = BackupChoice::None { boot: dfu::APP_BASE + 0x40000 };
        let s = check_bytes("os.bin", open_stomp_file(), &Against::Model(dfu::APP_BASE), &dual, false);
        assert!(s.ok && s.kind == "openStomp" && s.no_backup && s.backup.is_none(), "{:?}", s.failures);
        assert!(s.notes[0].starts_with("NO BACKUP"), "{:?}", s.notes);
        assert!(s.changes.is_empty());
        assert!(s.token.ends_with(":none-60040000"));
        let s = check_bytes("os.bin", open_stomp_file(), &Against::Model(dfu::APP_BASE + 0x40000), &tiny, false);
        assert!(s.ok && s.token.ends_with(":none-60080000"), "{:?}", s.failures);
        // a restore of some flash, offered without a backup: refused by the check, and by `check` before reading anything
        let s = check_bytes("r", dfu::restore_file(&unit(dfu::APP_BASE)), &Against::Model(dfu::APP_BASE), &dual, false);
        assert!(!s.ok);
        let store = BackupStore::new(tempdir("nobackup"));
        assert!(check(&store, &Source::Restore, &dual).unwrap_err().contains("needs a backup"));
        // a model that isn't one
        assert!(resolve(&store, &BackupChoice::None { boot: 0x6000_0000 }).is_err());
        let j: BackupChoice = serde_json::from_value(serde_json::json!({"type": "none", "boot": 0x6008_0000u32})).unwrap();
        assert_eq!(j, tiny);
        let _ = fs::remove_dir_all(&store.dir);
    }

    #[test]
    fn a_flash_without_a_backup_goes_through_for_the_model_it_was_checked_for() {
        let file = open_stomp_file();
        let mut bus = FakeBus::new(1, &stand_in(dfu::APP_BASE));
        run_flash(&mut bus, &unbacked(file.clone(), dfu::APP_BASE), &mut |_| {}, &mut |_, _| {}).unwrap();
        let records = DfuFile::parse(file.clone()).unwrap().records.len();
        assert_eq!(bus.writes.load(Ordering::SeqCst), records * dfu::NREP);
        {
            let sim = bus.sim.lock().unwrap();
            assert_eq!(sim.status, 2);
            assert!(sim.log.is_empty(), "{:?}", sim.log);
            assert_eq!(&sim.flash[off(dfu::APP_BASE) + 28..off(dfu::APP_BASE) + 32], b"OSFW");
        }
        // the page checked it for the other model: refused, nothing sent
        let mut bus = FakeBus::new(1, &stand_in(dfu::APP_BASE));
        let mut req = unbacked(file.clone(), dfu::APP_BASE);
        req.token = token(&file, &BackupChoice::None { boot: dfu::APP_BASE + 0x40000 });
        assert!(matches!(run_flash(&mut bus, &req, &mut |_| {}, &mut |_, _| {}), Err(FlashError::Refused(_))));
        // the same file checked for the Tiny Stomp goes through too (one file for every model, build 68 on)
        let mut bus = FakeBus::new(1, &stand_in(dfu::APP_BASE + 0x40000));
        run_flash(&mut bus, &unbacked(file.clone(), dfu::APP_BASE + 0x40000), &mut |_| {}, &mut |_, _| {}).unwrap();
        assert_eq!(&bus.sim.lock().unwrap().flash[off(dfu::APP_BASE + 0x40000) + 28..off(dfu::APP_BASE + 0x40000) + 32], b"OSFW");
        // an older one-model file (build 67 and before: the app in one slot, the fonts in the other): refused, nothing sent
        let img = DfuFile::parse(file.clone()).unwrap().image();
        let old = dfu::build_file(&[&img[..0x40000], &img[0x80000..0xC0000]].concat(), b"");
        let mut bus = FakeBus::new(1, &stand_in(dfu::APP_BASE));
        assert!(matches!(run_flash(&mut bus, &unbacked(old, dfu::APP_BASE), &mut |_| {}, &mut |_, _| {}), Err(FlashError::Refused(_))));
        assert_eq!(bus.writes.load(Ordering::SeqCst), 0);
        // a restore without a backup: refused first
        let mut req = unbacked(dfu::restore_file(&unit(dfu::APP_BASE)), dfu::APP_BASE);
        req.restore = true;
        match run_flash(&mut bus, &req, &mut |_| {}, &mut |_, _| {}) {
            Err(FlashError::Refused(why)) => assert!(why.contains("needs a backup")),
            other => panic!("{other:?}"),
        }
        assert_eq!((bus.writes.load(Ordering::SeqCst), bus.opened), (0, 0));
    }

    #[test]
    fn files_put_in_the_folder_are_taken_in_or_listed_with_the_reason() {
        let dir = tempdir("import");
        let store = BackupStore::new(dir.clone());
        let old = std::time::UNIX_EPOCH + Duration::from_secs(1_765_000_000);
        let place = |name: &str, data: &[u8]| {
            let p = dir.join(name);
            fs::write(&p, data).unwrap();
            fs::File::options().write(true).open(&p).unwrap().set_modified(old).unwrap();
            p
        };
        let good = unit(dfu::APP_BASE + 0x40000);
        let good_path = place("full tiny (fwread).bin", &good);
        place("short.bin", &good[..0x1000]);
        let mut insane = good.clone();
        insane[off(STAGING) + 3] ^= 1; // the staged loader copy differs
        let insane_path = place("insane.BIN", &insane);
        place("notes.txt", b"not a backup");
        place(".hidden.bin", &good);

        let list = store.list();
        assert_eq!(list.len(), 3, "{:?}", list.iter().map(|b| &b.file).collect::<Vec<_>>());
        let b = list.iter().find(|b| b.id == "full tiny (fwread)").unwrap();
        assert!(b.valid, "{:?}", b.problem);
        let m = b.meta.as_ref().unwrap();
        assert_eq!((m.source.as_str(), m.model.as_str(), m.firmware.as_deref(), m.product.as_deref()), ("imported", "Tiny Stomp", None, None));
        assert_eq!(m.sha256, hex(&sha256(&good)));
        assert_eq!(m.regions, region_crcs(&good));
        assert_eq!(DateTime::parse_from_rfc3339(&m.date).unwrap().timestamp(), 1_765_000_000);
        assert!(dir.join("full tiny (fwread).json").exists());
        // the file itself untouched: bytes and modification time
        assert!(fs::read(&good_path).unwrap() == good);
        assert_eq!(fs::metadata(&good_path).unwrap().modified().unwrap(), old);
        // usable like any backup, and the "This pedal" match works from its region CRCs
        assert!(store.load("full tiny (fwread)").unwrap().1 == good);
        let crcs: Vec<(String, u32)> = m.regions.iter().map(|(n, c)| (n.clone(), u32::from_str_radix(c, 16).unwrap())).collect();
        assert_eq!(matching(&list, &crcs), vec![b.id.clone()]);
        // the failures: listed, unusable, no sidecar
        let short = list.iter().find(|b| b.id == "short").unwrap();
        assert!(!short.valid && short.problem.as_deref().unwrap().contains("not a 16 MB"));
        let bad = list.iter().find(|b| b.id == "insane").unwrap();
        assert!(!bad.valid && bad.problem.as_deref().unwrap().contains("staged"), "{:?}", bad.problem);
        assert!(!dir.join("short.json").exists() && !dir.join("insane.json").exists());
        assert!(store.load("insane").is_err());

        // a second look hashes nothing again
        let hashed = store.hashed.load(Ordering::SeqCst);
        assert_eq!(hashed, 2);
        let again = store.list();
        assert_eq!(store.hashed.load(Ordering::SeqCst), hashed);
        assert_eq!(again, list);

        // the failing file fixed (same size, new time): looked at again and taken in
        fs::write(&insane_path, &good).unwrap();
        let fixed = store.list();
        assert!(fixed.iter().find(|b| b.id == "insane").unwrap().valid);
        assert_eq!(store.hashed.load(Ordering::SeqCst), hashed + 1);

        // a backup changed after its sidecar was written: unusable, and the sidecar is left as it was
        let side_before = fs::read(dir.join("full tiny (fwread).json")).unwrap();
        let mut changed = good.clone();
        changed[0x700000] ^= 1;
        fs::write(&good_path, &changed).unwrap();
        let b = store.list().into_iter().find(|b| b.id == "full tiny (fwread)").unwrap();
        assert!(!b.valid && b.problem.as_deref().unwrap().contains("changed since it was saved"), "{:?}", b.problem);
        assert_eq!(fs::read(dir.join("full tiny (fwread).json")).unwrap(), side_before);
        assert!(store.load("full tiny (fwread)").is_err());
        // ids are names, never paths
        for id in ["../x", "a/b", "a\\b", ".hidden", ""] {
            assert!(store.path(id).is_err() && store.load(id).is_err(), "{id}");
        }
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_flash_that_stops_says_where() {
        let backup = unit(dfu::APP_BASE);
        let mut bus = FakeBus::new(1, &backup);
        bus.fail_after = Some(9 * 40 + 3);
        let r = run_flash(&mut bus, &request(open_stomp_file(), &backup, false), &mut |_| {}, &mut |_, _| {});
        assert!(matches!(r, Err(FlashError::Stopped { at: 40, .. })), "{r:?}");
    }

    #[test]
    fn the_device_status_says_none_one_several_or_why_not() {
        let backup = unit(dfu::APP_BASE);
        assert_eq!(device_status(&mut FakeBus::new(0, &backup), None).1, DeviceStatus::None);
        let mut several = FakeBus::new(3, &backup);
        assert_eq!(device_status(&mut several, None).1, DeviceStatus::Several { count: 3 });
        assert_eq!(several.opened, 0);
        let mut one = FakeBus::new(1, &backup);
        let (id, s) = device_status(&mut one, None);
        assert_eq!(s, DeviceStatus::One { loader: None });
        // the same device isn't opened again on the next look
        let (_, again) = device_status(&mut one, Some((id.as_deref().unwrap(), &s)));
        assert_eq!((again, one.opened), (s, 1));
        let mut denied = FakeBus::new(1, &backup);
        denied.deny = true;
        assert_eq!(device_status(&mut denied, None).1, DeviceStatus::Denied { text: PERMISSION.into() });
        let j = serde_json::to_value(DeviceStatus::One { loader: Some("20201210".into()) }).unwrap();
        assert_eq!(j, serde_json::json!({"state": "one", "loader": "20201210"}));
        assert_eq!(serde_json::to_value(DeviceStatus::Several { count: 2 }).unwrap(), serde_json::json!({"state": "several", "count": 2}));
    }
}
