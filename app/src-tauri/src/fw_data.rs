//! Open Stomp custom firmware: a backup of the pedal's own data (NAM / IR slots, presets, settings; from build 77 the installed
//! effects and shells too), so a trip to the stock firmware and back loses nothing. The data lives in three flash areas (open-stomp-firmware
//! firmware/drivers/{flash.h,slots.h,presets.h}); SORAN's official update overwrites the first and the third, nothing
//! but Open Stomp writes the second. The worker in [`crate::fw`] reads them with `flashread` (build 66) and puts them back with
//! `datawrite` (build 67); this module is the file: a zip (`.osdata`) with `meta.json` and one `area-<offset>.bin`
//! per area, kept in Documents/Open Stomp/Data and never overwritten.

use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use chrono::{DateTime, Local};
use open_stomp_flash::crc32;
use open_stomp_flash::sha256::{hex, sha256};
use serde::{Deserialize, Serialize};

use crate::fw_layout::{Report, for_build, needs_old_layout};

/// The data areas: (offset from 0x60000000, length). A: NAM / IR slots 11-100 and presets 21-100 (the official
/// update overwrites it); B: NAM / IR slots 1-10, the "last used" log, settings, the crash record, presets 1-20;
/// C (build 77 on): the installed effects, then the shells and their settings. From build 195 all three hold any of the slots,
/// effects and shells (the firmware's drivers/pool.h).
/// D, E, F (build 200): what was SORAN's old data, for the shared storage too.
pub const AREAS: [(u32, u32); 6] =
    [(0x0020_0000, 0x0049_0000), (0x00EE_0000, 0x0012_0000), (0x0070_0000, 0x0038_0000), (0x00A8_0000, 0x003C_0000), (0x0019_0000, 0x0007_0000), (0x0069_0000, 0x0007_0000)];
/// The first build with installed effects, with shells, with both in one storage, and with the slots in it too.
pub const EFFECTS_BUILD: u32 = 77;
pub const SHELLS_BUILD: u32 = 185;
pub const SHARED_BUILD: u32 = 194;
pub const POOL_BUILD: u32 = 195;
/// ... and with the areas D, E and F in it.
pub const WIDE_BUILD: u32 = 200;

/// How much of area `a` a pedal on `build` takes back (`datawrite`): area C came with the effects, its end with the shells.
pub fn takes(a: usize, build: u32) -> u32 {
    match a {
        2 if build < EFFECTS_BUILD => 0,
        2 if build < SHELLS_BUILD => 0x20_0000,
        3.. if build < WIDE_BUILD => 0,
        _ => AREAS[a].1,
    }
}
/// The areas a backup of a pedal on `build` holds.
pub fn areas_of(build: u32) -> &'static [(u32, u32)] {
    if build < EFFECTS_BUILD {
        &AREAS[..2]
    } else if build < WIDE_BUILD {
        &AREAS[..3]
    } else {
        &AREAS
    }
}
/// `flashread` takes at most 64 KB, `flashcrc` 1 MB, `datawrite` 16 KB. The checks ask `flashcrc` for 256 KB at a
/// time: builds 66..68 read flash in the main loop without telling their hang watch, and 1 MB took close to its 2 s,
/// so now and then it fired mid-read and spoiled that very check (fixed in build 69; smaller pieces suit both).
pub const READ_CHUNK: u32 = 0x1_0000;
pub const CRC_PIECE: u32 = 0x4_0000;
pub const WRITE_BLOCK: u32 = 0x4000;
/// The firmware's crash / hang record (main.c CRASH_OFF), inside area B: a backup carries whatever record was there,
/// but putting an old one back would show it again at the next start, so a restore leaves that sector erased.
pub const CRASH_SECTOR: u32 = 0x00F5_A000;

/// Before a restore: the crash record's sector erased (0xFF) in area B.
pub fn blank_crash_record(areas: &mut [Vec<u8>]) {
    let (off, len) = AREAS[1];
    if let Some(b) = areas.get_mut(1)
        && b.len() == len as usize
        && (off..off + len).contains(&CRASH_SECTOR)
    {
        let at = (CRASH_SECTOR - off) as usize;
        b[at..at + 0x1000].fill(0xFF);
    }
}
/// `flashread` / `flashcrc` from build 66, `datawrite` from 67.
pub const BACKUP_BUILD: u32 = 66;
pub const RESTORE_BUILD: u32 = 67;
pub const EXT: &str = "osdata";
/// 1: areas A and B; 2: C too; 3: all six (a Manager before it says it can't read the format).
pub const FORMAT: u32 = 3;
/// What the user must do after a restore: until it restarts the pedal no longer saves its settings, so the old ones in
/// its memory can't overwrite what was put back.
pub const RESTART: &str = "Done. Switch the pedal off and on now, before changing anything on it.";

pub fn area_name(offset: u32) -> String {
    format!("area-{offset:08x}.bin")
}

/// `version` reply ("0.9.0 build 67 model=2", as FwState keeps it): (build, model number).
pub fn parse_version(v: &str) -> (Option<u32>, Option<u32>) {
    let mut w = v.split_whitespace();
    let mut build = None;
    let mut model = None;
    while let Some(t) = w.next() {
        if t == "build" {
            build = w.next().and_then(|b| b.parse().ok());
        } else if let Some(m) = t.strip_prefix("model=") {
            model = m.parse().ok();
        }
    }
    (build, model)
}

/// The `version` reply's model number: the unit config's "BOOT JME=n".
pub fn model_name(n: u32) -> Option<&'static str> {
    match n {
        1 => Some("Dual Stomp"),
        2 => Some("Dual Stomp Lite"),
        3 => Some("Tiny Stomp"),
        _ => None,
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Region {
    pub offset: u32,
    pub length: u32,
    pub sha256: String,
    /// 8 hex digits.
    pub crc32: String,
}

/// Used presets and slots: (number from 1, name).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Summary {
    pub presets: Vec<(usize, String)>,
    pub nam: Vec<(usize, String)>,
    pub ir: Vec<(usize, String)>,
    /// Installed effects and shells, by name (format 2).
    #[serde(default)]
    pub effects: Vec<String>,
    #[serde(default)]
    pub shells: Vec<String>,
}

impl Summary {
    pub fn of(presets: &[Option<String>], nam: &[Option<String>], ir: &[Option<String>]) -> Summary {
        let used = |l: &[Option<String>]| l.iter().enumerate().filter_map(|(i, n)| n.clone().map(|n| (i + 1, n))).collect();
        Summary { presets: used(presets), nam: used(nam), ir: used(ir), ..Summary::default() }
    }
}

/// `meta.json`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DataMeta {
    pub format: u32,
    /// RFC 3339, local time.
    pub created: String,
    /// The `version` reply: "0.9.0 build 67 model=2".
    pub firmware: Option<String>,
    pub build: Option<u32>,
    /// The model number (`version` model=) and its name.
    pub model_id: Option<u32>,
    pub model: Option<String>,
    /// CRC-32 of the boot program and the unit config (install.rs `ID_REGIONS`), 8 hex digits: which pedal it is.
    pub unit: Vec<(String, String)>,
    pub regions: Vec<Region>,
    pub summary: Summary,
    pub app: String,
}

impl DataMeta {
    pub fn new(firmware: Option<&str>, unit: Vec<(String, u32)>, areas: &[Vec<u8>], summary: Summary, now: DateTime<Local>) -> DataMeta {
        let (build, model_id) = firmware.map(parse_version).unwrap_or_default();
        DataMeta {
            format: match areas.len() { 0..=2 => 1, 3 => 2, _ => FORMAT },
            created: now.to_rfc3339(),
            firmware: firmware.map(str::to_owned),
            build,
            model_id,
            model: model_id.and_then(model_name).map(str::to_owned),
            unit: unit.into_iter().map(|(n, c)| (n, format!("{c:08x}"))).collect(),
            regions: AREAS
                .iter()
                .zip(areas)
                .map(|(&(offset, length), d)| Region { offset, length, sha256: hex(&sha256(d)), crc32: format!("{:08x}", crc32(d)) })
                .collect(),
            summary,
            app: format!("Open Stomp Manager {}", crate::version_long()),
        }
    }

    /// Whether the pedal that reported `unit` (name, CRC) is the one this was read from.
    pub fn same_unit(&self, unit: &[(String, u32)]) -> bool {
        !unit.is_empty()
            && unit.iter().all(|(n, c)| self.unit.iter().any(|(m, h)| m == n && u32::from_str_radix(h, 16).ok() == Some(*c)))
    }
}

/// A data backup as the frontend lists it.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DataInfo {
    pub id: String,
    pub file: String,
    pub path: String,
    pub valid: bool,
    pub problem: Option<String>,
    pub meta: Option<DataMeta>,
}

/// A data backup checked before it is put back, against the pedal connected now.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DataCheck {
    pub meta: DataMeta,
    pub file: String,
    /// It was read from this pedal (its boot program and unit config CRCs match); None: the pedal can't tell.
    pub same_unit: Option<bool>,
    /// The same model; None: unknown on either side.
    pub same_model: Option<bool>,
    /// Why it can't be put back now (no pedal, Bluetooth, a build before 67, a part of it missing), or None.
    pub blocked: Option<String>,
    /// What happens to the installed effects and shells, when that needs saying.
    pub note: Option<String>,
    /// The pedal's firmware is from before the way the backup stores things: it goes back laid out the older way, with this.
    pub converted: Option<Report>,
}

/// The backup has to be laid out the older way for a pedal running `build` ([`crate::fw_layout`]).
pub fn converts(meta: &DataMeta, build: u32) -> bool {
    needs_old_layout(meta.build.unwrap_or(0), build)
}

/// Why this backup can't go on a pedal running `build`: a part of the storage it needs isn't in it.
pub fn wrong_build(meta: &DataMeta, build: u32) -> Option<String> {
    let made = meta.build.unwrap_or(0);
    // (an older Manager's: from build 195 on it left out a part of the slots)
    (meta.regions.len() < 3 && made >= POOL_BUILD && converts(meta, build)).then(|| {
        format!("This backup was made by an older Manager and lacks a part of what build {made} stores. It can't be laid out for build {build}: update the pedal first.")
    })
}

/// What putting this backup on a pedal running `build` does to its effects and shells, when it isn't just "replaced".
pub fn effects_note(meta: &DataMeta, build: u32) -> Option<String> {
    if meta.regions.len() < 3 {
        return if build >= POOL_BUILD {
            Some("This backup is from before backups held installed effects and shells. Those on the pedal stay where they can, but the ones stored in the part this backup fills are erased and have to be installed again.".into())
        } else if build >= EFFECTS_BUILD {
            Some("This backup is from before backups held installed effects and shells: those on the pedal stay as they are.".into())
        } else {
            None
        };
    }
    if converts(meta, build) {
        Some("This pedal's firmware is older than the backup and stores things another way. The backup is laid out for it first; the file stays as it is.".into())
    } else if build < EFFECTS_BUILD {
        Some("This pedal's firmware has no installed effects: those in the backup are left out.".into())
    } else if build < SHELLS_BUILD && !meta.summary.shells.is_empty() {
        Some("This pedal's firmware has no shells: those in the backup are left out.".into())
    } else {
        None
    }
}

/// Check the whole file, then compare it with the pedal: its unit CRCs (None: unknown), its `version` reply.
pub fn check(path: &Path, unit: Option<&[(String, u32)]>, version: Option<&str>, blocked: Option<String>) -> Result<DataCheck, String> {
    let (meta, areas) = read_file(path)?;
    let (build, model) = version.map(parse_version).unwrap_or_default();
    Ok(DataCheck {
        file: path.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default(),
        same_unit: unit.map(|u| meta.same_unit(u)),
        same_model: meta.model_id.zip(model).map(|(a, b)| a == b),
        blocked: blocked.or_else(|| wrong_build(&meta, build?)),
        note: build.and_then(|b| effects_note(&meta, b)),
        converted: build.filter(|&b| areas.len() > 2 && converts(&meta, b)).map(|b| for_build(&areas, b).1),
        meta,
    })
}

/// Why the pedal (its `version` reply; None: not connected or unknown) can't take a restore, or None.
pub fn restore_blocked(connected: bool, usb: bool, version: Option<&str>) -> Option<String> {
    if !connected {
        return Some("Connect the pedal with Open Stomp over USB to put data back.".into());
    }
    if !usb {
        return Some("Putting data back needs the USB cable: it isn't possible over Bluetooth.".into());
    }
    match version.map(parse_version) {
        Some((Some(b), _)) if b >= RESTORE_BUILD => None,
        _ => Some(format!("Putting data back needs Open Stomp build {RESTORE_BUILD} or later. Install a newer build first.")),
    }
}

/// Write a data backup to `path`, a new file (never over one): Ok(false) if `path` exists.
pub fn write_file(path: &Path, meta: &DataMeta, areas: &[Vec<u8>]) -> Result<bool, String> {
    let f = match OpenOptions::new().write(true).create_new(true).open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Ok(false),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let written = (|| -> Result<(), String> {
        let mut z = zip::ZipWriter::new(f);
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        z.start_file("meta.json", opts).map_err(|e| e.to_string())?;
        z.write_all(serde_json::to_string_pretty(meta).map_err(|e| e.to_string())?.as_bytes()).map_err(|e| e.to_string())?;
        for (&(offset, _), d) in AREAS.iter().zip(areas) {
            z.start_file(area_name(offset), opts).map_err(|e| e.to_string())?;
            z.write_all(d).map_err(|e| e.to_string())?;
        }
        z.finish().map_err(|e| e.to_string())?.sync_all().map_err(|e| e.to_string())
    })();
    if let Err(e) = written {
        let _ = fs::remove_file(path);
        return Err(format!("{}: {e}", path.display()));
    }
    Ok(true)
}

fn open_zip(path: &Path) -> Result<zip::ZipArchive<fs::File>, String> {
    let f = fs::File::open(path).map_err(|e| format!("can't be read: {e}"))?;
    zip::ZipArchive::new(f).map_err(|e| format!("not a data backup (not a zip: {e})"))
}

fn read_meta(z: &mut zip::ZipArchive<fs::File>) -> Result<DataMeta, String> {
    let mut text = String::new();
    z.by_name("meta.json").map_err(|_| "not a data backup (no meta.json)".to_owned())?.read_to_string(&mut text).map_err(|e| e.to_string())?;
    let meta: DataMeta = serde_json::from_str(&text).map_err(|e| format!("its meta.json can't be read: {e}"))?;
    let want: &[(u32, u32)] = match meta.format {
        1 => &AREAS[..2],
        2 => &AREAS[..3],
        FORMAT => &AREAS,
        n => return Err(format!("format {n} is newer than this Manager reads (up to {FORMAT}): update the Manager")),
    };
    let regions: Vec<(u32, u32)> = meta.regions.iter().map(|r| (r.offset, r.length)).collect();
    if regions != want {
        return Err("its areas are not exactly the pedal's data areas".into());
    }
    Ok(meta)
}

/// Just the meta, checked (for the list: no hashing).
pub fn read_meta_of(path: &Path) -> Result<DataMeta, String> {
    read_meta(&mut open_zip(path)?)
}

/// The whole backup, checked: the format, the areas exactly A, B (and C), each area's length, SHA-256 and CRC.
pub fn read_file(path: &Path) -> Result<(DataMeta, Vec<Vec<u8>>), String> {
    let mut z = open_zip(path)?;
    let meta = read_meta(&mut z)?;
    let mut areas = Vec::new();
    for r in &meta.regions {
        let name = area_name(r.offset);
        let mut d = Vec::new();
        let entry = z.by_name(&name).map_err(|_| format!("{name} is missing"))?;
        // (never more than the area: a damaged length field can't make this read without end)
        entry.take(r.length as u64 + 1).read_to_end(&mut d).map_err(|e| format!("{name}: {e}"))?;
        if d.len() != r.length as usize {
            return Err(format!("{name} is {} bytes, not {}", d.len(), r.length));
        }
        if hex(&sha256(&d)) != r.sha256 || format!("{:08x}", crc32(&d)) != r.crc32 {
            return Err(format!("{name} is not what was saved (its SHA-256 differs): the file is damaged"));
        }
        areas.push(d);
    }
    Ok((meta, areas))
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

fn valid_id(id: &str) -> Result<(), String> {
    let ok = !id.is_empty() && !id.starts_with('.') && !id.contains(['/', '\\', '\0']);
    if ok { Ok(()) } else { Err(format!("not a data backup: {id}")) }
}

pub struct DataStore {
    pub dir: PathBuf,
}

impl DataStore {
    /// Save a new `<model>-<YYYY-MM-DD-HHMM>[-n].osdata`; never over a file that exists.
    pub fn save(&self, meta: &DataMeta, areas: &[Vec<u8>], now: DateTime<Local>) -> Result<DataInfo, String> {
        fs::create_dir_all(&self.dir).map_err(|e| format!("{}: {e}", self.dir.display()))?;
        let base = format!("{}-{}", slug(meta.model.as_deref().unwrap_or("open-stomp")), now.format("%Y-%m-%d-%H%M"));
        for n in 1..1000 {
            let id = if n == 1 { base.clone() } else { format!("{base}-{n}") };
            if write_file(&self.dir.join(format!("{id}.{EXT}")), meta, areas)? {
                return Ok(self.info(&id, Ok(meta.clone())));
            }
        }
        Err(format!("{}: no free file name for {base}", self.dir.display()))
    }

    fn info(&self, id: &str, meta: Result<DataMeta, String>) -> DataInfo {
        let file = format!("{id}.{EXT}");
        let path = self.dir.join(&file).display().to_string();
        match meta {
            Ok(m) => DataInfo { id: id.into(), file, path, valid: true, problem: None, meta: Some(m) },
            Err(e) => DataInfo { id: id.into(), file, path, valid: false, problem: Some(e), meta: None },
        }
    }

    /// The data backups in the folder, newest first (each read just far enough to check its meta), then the others.
    pub fn list(&self) -> Vec<DataInfo> {
        let Ok(rd) = fs::read_dir(&self.dir) else { return Vec::new() };
        let mut out: Vec<DataInfo> = rd
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                let (id, ext) = name.rsplit_once('.')?;
                (ext.eq_ignore_ascii_case(EXT) && valid_id(id).is_ok()).then(|| self.info(id, read_meta_of(&e.path())))
            })
            .collect();
        let date = |d: &DataInfo| d.meta.as_ref().and_then(|m| DateTime::parse_from_rfc3339(&m.created).ok());
        out.sort_by(|a, b| b.valid.cmp(&a.valid).then_with(|| date(b).cmp(&date(a))).then_with(|| a.id.cmp(&b.id)));
        out
    }

    pub fn path(&self, id: &str) -> Result<PathBuf, String> {
        valid_id(id)?;
        let p = self.dir.join(format!("{id}.{EXT}"));
        if p.is_file() { Ok(p) } else { Err(format!("no data backup {id}")) }
    }
}

/// The blocks a restore of `n` areas onto a pedal on `build` goes through, in order: (area, offset, index into its data).
pub fn blocks(n: usize, build: u32) -> Vec<(usize, u32, usize)> {
    let mut out = Vec::new();
    for (a, &(off, _)) in AREAS.iter().enumerate().take(n) {
        let len = takes(a, build);
        let mut at = 0;
        while at < len {
            out.push((a, off + at, at as usize));
            at += WRITE_BLOCK;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tempdir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("osm-data-test-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn areas() -> Vec<Vec<u8>> {
        areas_of(67).iter().map(|&(o, l)| (0..l).map(|i| (((o + i) * 31) >> 3) as u8).collect()).collect()
    }

    fn meta(a: &[Vec<u8>]) -> DataMeta {
        let s = Summary::of(&[Some("Clean".into()), None, Some("Lead".into())], &[Some("SVT".into())], &[]);
        DataMeta::new(Some("0.9.0 build 67 model=2"), vec![("boot".into(), 0x1234), ("config".into(), 0xABCD)], a, s, Local::now())
    }

    #[test]
    fn the_file_round_trips_and_is_never_overwritten() {
        let dir = tempdir("store");
        let store = DataStore { dir: dir.clone() };
        let a = areas();
        let m = meta(&a);
        assert_eq!((m.build, m.model_id, m.model.as_deref()), (Some(67), Some(2), Some("Dual Stomp Lite")));
        assert_eq!(m.summary.presets, vec![(1, "Clean".to_string()), (3, "Lead".to_string())]);
        let now = Local::now();
        let one = store.save(&m, &a, now).unwrap();
        let two = store.save(&m, &a, now).unwrap();
        assert_eq!(one.id, format!("dual-stomp-lite-{}", now.format("%Y-%m-%d-%H%M")));
        assert_eq!(two.id, format!("{}-2", one.id));
        let (back, data) = read_file(Path::new(&one.path)).unwrap();
        assert_eq!(back, m);
        assert!(data == a);
        assert!(back.same_unit(&[("boot".into(), 0x1234), ("config".into(), 0xABCD)]));
        assert!(!back.same_unit(&[("boot".into(), 0x1234), ("config".into(), 0xABCE)]));
        assert!(!back.same_unit(&[]));
        assert_eq!(store.list().len(), 2);
        assert!(store.path("../x").is_err());
        // checked against the pedal connected now
        let c = check(Path::new(&one.path), Some(&[("boot".into(), 0x1234), ("config".into(), 0xABCD)]), Some("0.9.0 build 67 model=1"), None).unwrap();
        assert_eq!((c.same_unit, c.same_model), (Some(true), Some(false)));
        let c = check(Path::new(&one.path), None, None, restore_blocked(true, true, Some("0.9.0 build 66 model=2"))).unwrap();
        assert_eq!((c.same_unit, c.same_model), (None, None));
        assert!(c.blocked.unwrap().contains("build 67"));
        assert!(restore_blocked(true, false, Some("0.9.0 build 67 model=2")).unwrap().contains("USB"));
        assert_eq!(restore_blocked(true, true, Some("0.9.0 build 67 model=2")), None);
        let _ = fs::remove_dir_all(dir);
    }

    /// A copy of `src` with `edit` applied to its entries (name -> bytes).
    fn rewrite(src: &Path, dst: &Path, edit: impl Fn(&str, Vec<u8>) -> Option<Vec<u8>>) {
        let mut z = zip::ZipArchive::new(fs::File::open(src).unwrap()).unwrap();
        let mut w = zip::ZipWriter::new(fs::File::create(dst).unwrap());
        for i in 0..z.len() {
            let mut e = z.by_index(i).unwrap();
            let name = e.name().unwrap().to_string();
            let mut d = Vec::new();
            e.read_to_end(&mut d).unwrap();
            if let Some(d) = edit(&name, d) {
                w.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
                w.write_all(&d).unwrap();
            }
        }
        w.finish().unwrap();
    }

    #[test]
    fn damaged_or_odd_files_are_refused() {
        let dir = tempdir("bad");
        let store = DataStore { dir: dir.clone() };
        let a = areas();
        let good = store.save(&meta(&a), &a, Local::now()).unwrap();
        let src = PathBuf::from(&good.path);
        type Edit = Box<dyn Fn(&str, Vec<u8>) -> Option<Vec<u8>>>;
        let cases: Vec<(&str, Edit, &str)> = vec![
            ("flipped", Box::new(|n, mut d| {
                if n == "area-00ee0000.bin" {
                    d[100] ^= 1;
                }
                Some(d)
            }), "damaged"),
            ("short", Box::new(|n, d| Some(if n == "area-00200000.bin" { d[..1000].to_vec() } else { d })), "bytes"),
            ("missing", Box::new(|n, d| (n != "area-00200000.bin").then_some(d)), "missing"),
            ("regions", Box::new(|n, d| {
                if n != "meta.json" {
                    return Some(d);
                }
                let mut m: DataMeta = serde_json::from_slice(&d).unwrap();
                m.regions[0].offset = 0x0004_0000; // the app: never
                Some(serde_json::to_vec(&m).unwrap())
            }), "areas"),
            ("format", Box::new(|n, d| {
                if n != "meta.json" {
                    return Some(d);
                }
                let mut m: DataMeta = serde_json::from_slice(&d).unwrap();
                m.format = 4;
                Some(serde_json::to_vec(&m).unwrap())
            }), "format"),
            // an old Manager's check, turned round: format 2 with only two areas isn't one
            ("two-of-three", Box::new(|n, d| {
                if n != "meta.json" {
                    return Some(d);
                }
                let mut m: DataMeta = serde_json::from_slice(&d).unwrap();
                m.format = 2;
                Some(serde_json::to_vec(&m).unwrap())
            }), "areas"),
        ];
        for (name, edit, why) in cases {
            let p = dir.join(format!("{name}.{EXT}"));
            rewrite(&src, &p, edit);
            let e = read_file(&p).unwrap_err();
            assert!(e.contains(why), "{name}: {e}");
        }
        fs::write(dir.join(format!("text.{EXT}")), "hello").unwrap();
        assert!(read_file(&dir.join(format!("text.{EXT}"))).unwrap_err().contains("not a zip"));
        // listed, the bad ones unusable (those whose meta itself is wrong; a damaged area shows when restoring)
        let list = store.list();
        assert!(list[0].valid);
        assert!(list.iter().any(|d| d.id == "regions" && !d.valid));
        assert!(list.iter().any(|d| d.id == "text" && !d.valid));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn blocks_cover_both_areas_in_16_kb_steps() {
        let b = blocks(2, 67);
        assert_eq!(b.len(), (0x49_0000 + 0x12_0000) / 0x4000);
        // the third: as much as the pedal's firmware takes
        let third = |build| blocks(3, build).len() - b.len();
        assert_eq!((third(76), third(100), third(190), third(195)), (0, 0x20_0000 / 0x4000, 0x38_0000 / 0x4000, 0x38_0000 / 0x4000));
        assert_eq!(b[0], (0, 0x0020_0000, 0));
        assert_eq!(*b.last().unwrap(), (1, 0x00FF_C000, 0x11_C000));
        assert!(b.iter().all(|&(a, off, _)| off >= AREAS[a].0 && off + WRITE_BLOCK <= AREAS[a].0 + AREAS[a].1));
        assert_eq!(parse_version("0.9.0 build 66 model=3"), (Some(66), Some(3)));
        assert_eq!(parse_version("0.8.0"), (None, None));
    }

    #[test]
    fn a_backup_with_effects_and_where_it_can_go() {
        let dir = tempdir("three");
        let store = DataStore { dir: dir.clone() };
        let a: Vec<Vec<u8>> = areas_of(190).iter().map(|&(o, l)| (0..l).map(|i| (((o + i) * 31) >> 3) as u8).collect()).collect();
        let mut m = DataMeta::new(Some("1.2.2 build 195 model=3"), vec![], &a, Summary { effects: vec!["Klone".into()], shells: vec!["Big Stage".into()], ..Summary::default() }, Local::now());
        assert_eq!((m.format, m.regions.len()), (2, 3));
        let f = store.save(&m, &a, Local::now()).unwrap();
        let (back, data) = read_file(Path::new(&f.path)).unwrap();
        assert!(back == m && data == a);
        // made with everything in one storage: laid out the older way for firmware before that
        assert_eq!(([194, 190, 67].map(|b| converts(&m, b)), converts(&m, 195), converts(&m, 196)), ([true; 3], false, false));
        assert_eq!(wrong_build(&m, 190), None);
        assert!(effects_note(&m, 190).unwrap().contains("laid out for it"));
        // ... which takes all of it
        let mut two = m.clone();
        two.regions.truncate(2);
        assert!(wrong_build(&two, 190).unwrap().contains("lacks a part"));
        assert_eq!(wrong_build(&two, 196), None);
        m.build = Some(194);
        assert_eq!((converts(&m, 193), converts(&m, 195)), (true, false));
        m.build = Some(190);
        assert_eq!((wrong_build(&m, 100), wrong_build(&m, 195)), (None, None));
        assert!(effects_note(&m, 70).unwrap().contains("no installed effects"));
        assert!(effects_note(&m, 100).unwrap().contains("no shells"));
        assert_eq!(effects_note(&m, 195), None);
        m.regions.truncate(2);
        assert_eq!(effects_note(&m, 70), None);
        assert!(effects_note(&m, 190).unwrap().contains("stay as they are"));
        assert!(effects_note(&m, 195).unwrap().contains("installed again"));
        // an old file's summary has no effects
        assert_eq!(serde_json::from_str::<Summary>(r#"{"presets":[],"nam":[],"ir":[]}"#).unwrap(), Summary::default());
        let c = check(Path::new(&f.path), None, Some("1.2.2 build 194 model=3"), None).unwrap();
        assert!(c.blocked.is_none() && c.converted.is_some() && c.note.is_some());
        let c = check(Path::new(&f.path), None, Some("1.2.2 build 196 model=3"), None).unwrap();
        assert!(c.converted.is_none() && c.note.is_none());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_backup_of_all_six_areas() {
        let dir = tempdir("six");
        let store = DataStore { dir: dir.clone() };
        assert_eq!([76, 77, 199, 200].map(|b| areas_of(b).len()), [2, 3, 3, 6]);
        // (none of them where the firmware's code can grow, in update mode's copy, or on the owner's IRs from SORAN's firmware)
        for (o, l) in AREAS {
            assert!(o >= 0x19_0000 && !(o < 0xEE_0000 && o + l > 0xE4_0000), "{o:#x}");
            assert!(o.is_multiple_of(WRITE_BLOCK) && l.is_multiple_of(WRITE_BLOCK));
        }
        let a: Vec<Vec<u8>> = areas_of(200).iter().map(|&(o, l)| (0..l).map(|i| (((o + i) * 31) >> 3) as u8).collect()).collect();
        let m = DataMeta::new(Some("2.0.0 build 200 model=1"), vec![], &a, Summary::default(), Local::now());
        assert_eq!((m.format, m.regions.len()), (3, 6));
        let f = store.save(&m, &a, Local::now()).unwrap();
        let (back, data) = read_file(Path::new(&f.path)).unwrap();
        assert!(back == m && data == a);
        assert_eq!((converts(&m, 199), converts(&m, 200)), (true, false));
        assert_eq!(blocks(6, 199).len(), blocks(3, 199).len());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_restore_leaves_the_crash_record_out() {
        let mut areas = vec![vec![0x11u8; AREAS[0].1 as usize], vec![0x22u8; AREAS[1].1 as usize]];
        blank_crash_record(&mut areas);
        let at = (CRASH_SECTOR - AREAS[1].0) as usize;
        assert!(areas[1][at..at + 0x1000].iter().all(|&b| b == 0xFF));
        assert!(areas[1][..at].iter().chain(&areas[1][at + 0x1000..]).all(|&b| b == 0x22));
        assert!(areas[0].iter().all(|&b| b == 0x11));
    }
}
