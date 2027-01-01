//! Open Stomp custom firmware: presets exported together with the NAM model and IR they use, and imported onto any
//! Open Stomp pedal (the slots remapped to where the models are, or go, on that pedal). The formats are the firmware's
//! (open-stomp-firmware firmware/drivers/presets.{h,c}, slots.{h,c}); the worker in [`crate::fw`] reads them with
//! `flashread` (build 66) and writes a preset's sector with `datawrite` (build 67), the models with `upload` + `save`.
//!
//! Files: `.ospreset` (one preset: `preset.json`, `nam.osslot`, `ir.osslot`) and `.ospresets` (several:
//! `presets.json`, `slots/nam-<payload crc>.osslot`, `slots/ir-<payload crc>.osslot`, each model once). An `.osslot` is
//! a slot image exactly as in flash: the 72-byte header, then the payload. Firmware build 139: a preset whose chain has
//! the second Amp / Cab also carries its model / IR (`nam2`, `ir2`; in an `.ospreset`, `nam2.osslot` / `ir2.osslot`
//! when it differs from the first's).

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Seek, Write};
use std::path::Path;

use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};

use crate::fw::Kind;
use crate::fw_convert::crc32;

pub const PRESET_COUNT: usize = 100;
pub const SECTOR: usize = 0x1000;
pub const PRESET_NAME: usize = 24;
pub const PRESET_KEY: usize = 16;
pub const PRESET_MAX: usize = 200;
const PRESET_HDR: usize = 16;
/// Models, and IRs, that firmware before build 199 has places for. Later ones keep as many as there is room for, with numbers below SLOT_MAX.
pub const SLOT_COUNT: usize = 100;
pub const SLOT_MAX: usize = crate::fw_proto::SLOTS_MAX;
pub const SLOT_HDR: usize = 72;
/// amp_model / cab_ir = 100: the last USB upload (RAM only).
pub const M_USB: u32 = 100;
/// The largest image `upload` takes (main.c UPLOAD_MAX).
pub const UPLOAD_MAX: usize = 16512;
pub const FORMAT: u32 = 1;
pub const EXPORT_BUILD: u32 = 66;
pub const IMPORT_BUILD: u32 = 67;
/// The keys that hold a slot number (scenes 2..4 would put their digit in front; the firmware keeps the model and IR
/// out of scenes, but a scened copy is remapped all the same).
pub const NAM_KEY: &str = "amp_model";
pub const IR_KEY: &str = "cab_ir";
/// Firmware build 139: the second Amp's model and the second Cab's IR.
pub const NAM2_KEY: &str = "amp2_model";
pub const IR2_KEY: &str = "cab2_ir";
/// Every slot key: its kind, and the chain position key that says the block is in the preset's chain (None: always
/// carried, as before build 139).
pub const SLOT_KEYS: [(Kind, &str, Option<&str>); 4] =
    [(Kind::Nam, NAM_KEY, None), (Kind::Ir, IR_KEY, None), (Kind::Nam, NAM2_KEY, Some("pos_amp2")), (Kind::Ir, IR2_KEY, Some("pos_cab2"))];

/// Can a preset's number be a slot's?
pub fn is_slot(i: usize) -> bool {
    i < SLOT_MAX && i != M_USB as usize
}

/// The first number free for a new model or IR (0-based). A list longer than 100 is build 199's: it goes on after its end.
pub fn free_slot<T>(list: &[Option<T>]) -> Option<usize> {
    let more = (list.len() > SLOT_COUNT).then_some(list.len());
    list.iter().enumerate().position(|(i, x)| x.is_none() && is_slot(i)).or(more).filter(|&i| is_slot(i))
}

/// presets.c preset_offset: preset i (0-based).
pub fn preset_offset(i: usize) -> u32 {
    assert!(i < PRESET_COUNT);
    if i < 20 { 0x00F6_0000 + i as u32 * 0x1000 } else { 0x003E_0000 + (i as u32 - 20) * 0x1000 }
}

/// slots.c slot_offset: slot i (0-based) of a kind.
pub fn slot_offset(kind: Kind, i: usize) -> u32 {
    assert!(i < SLOT_COUNT);
    let i = i as u32;
    let size = slot_capacity(kind) as u32;
    let (b1, b2, b3) = match kind {
        Kind::Nam => (0x00EE_0000, 0x0020_0000, 0x0043_0000),
        Kind::Ir => (0x00F0_8000, 0x002A_0000, 0x004F_8000),
    };
    if i >= 50 {
        b3 + (i - 50) * size
    } else if i >= 10 {
        b2 + (i - 10) * size
    } else {
        b1 + i * size
    }
}

pub fn slot_capacity(kind: Kind) -> usize {
    match kind {
        Kind::Nam => 0x4000,
        Kind::Ir => 0x8000,
    }
}

pub fn kind_code(kind: Kind) -> u32 {
    match kind {
        Kind::Nam => 1,
        Kind::Ir => 2,
    }
}

fn kind_word(kind: Kind) -> &'static str {
    match kind {
        Kind::Nam => "nam",
        Kind::Ir => "ir",
    }
}

fn rd32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

/// Bytes up to the first NUL, as text.
fn cstr(b: &[u8]) -> String {
    String::from_utf8_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())]).into_owned()
}

// ───────────────────────────── a preset's image ─────────────────────────────

/// A preset as the firmware stores it: its name and its entries, in order (keys may repeat: the CC map's "@..." ones).
#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub name: String,
    pub values: Vec<(String, f32)>,
}

impl Preset {
    /// presets.c load_image_at: None when the sector holds no preset (or a damaged one, which the pedal ignores too).
    pub fn parse(img: &[u8]) -> Option<Preset> {
        if img.len() < PRESET_HDR + PRESET_NAME || &img[..4] != b"OSPR" || rd32(img, 4) != 1 {
            return None;
        }
        let n = rd32(img, 8) as usize;
        let len = PRESET_HDR + PRESET_NAME + n * 20;
        if n > PRESET_MAX || len > img.len() || crc32(&img[PRESET_HDR..len]) != rd32(img, 12) {
            return None;
        }
        let name = cstr(&img[PRESET_HDR..PRESET_HDR + PRESET_NAME - 1]);
        let values = img[PRESET_HDR + PRESET_NAME..len]
            .chunks(20)
            .map(|e| (cstr(&e[..PRESET_KEY - 1]), f32::from_bits(rd32(e, PRESET_KEY))))
            .collect();
        Some(Preset { name, values })
    }

    /// presets.c write_at: the image (16 + 24 + 20 n bytes), exactly as the pedal writes it.
    pub fn image(&self) -> Result<Vec<u8>, String> {
        let n = self.values.len();
        if n > PRESET_MAX {
            return Err(format!("{} values (a preset holds at most {PRESET_MAX})", n));
        }
        let len = PRESET_HDR + PRESET_NAME + n * 20;
        let mut img = vec![0u8; len];
        img[..4].copy_from_slice(b"OSPR");
        img[4..8].copy_from_slice(&1u32.to_le_bytes());
        img[8..12].copy_from_slice(&(n as u32).to_le_bytes());
        for (k, b) in self.name.bytes().take_while(|&b| b != 0).take(PRESET_NAME - 1).enumerate() {
            img[PRESET_HDR + k] = b;
        }
        for (j, (key, v)) in self.values.iter().enumerate() {
            let e = PRESET_HDR + PRESET_NAME + j * 20;
            for (c, b) in key.bytes().take_while(|&b| b != 0).take(PRESET_KEY - 1).enumerate() {
                img[e + c] = b;
            }
            img[e + PRESET_KEY..e + 20].copy_from_slice(&v.to_bits().to_le_bytes());
        }
        let crc = crc32(&img[PRESET_HDR..]);
        img[12..16].copy_from_slice(&crc.to_le_bytes());
        Ok(img)
    }

    /// The whole 4 KB sector for `datawrite`: the image, then erased flash (0xFF), as after the pedal's own write.
    pub fn sector(&self) -> Result<Vec<u8>, String> {
        let mut s = self.image()?;
        s.resize(SECTOR, 0xFF);
        Ok(s)
    }

    /// The slots of a kind it plays (0-based): an Amp's or Cab's only while it is in the chain.
    pub fn slots_used(&self, kind: Kind) -> Vec<u32> {
        let value = |key: &str| self.values.iter().find(|(k, _)| k == key).map(|(_, v)| *v);
        // (a free chain can be without the first ones too)
        let free = value("chain_free").is_some_and(|v| v > 0.5);
        let out_of_it = |key: &str| free && value(if key == NAM_KEY { "pos_amp" } else { "pos_cab" }).is_some_and(|v| v < -0.5);
        let mut out: Vec<u32> = SLOT_KEYS
            .iter()
            .filter(|(k, key, pos)| *k == kind && pos.map_or_else(|| !out_of_it(key), |pos| value(pos).is_some_and(|v| v >= -0.5)))
            .filter_map(|(_, key, _)| self.slot_ref(key))
            .filter(|&s| is_slot(s as usize))
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// The installed effects' numbers it has: the types of its blocks, in every scene.
    pub fn effects(&self) -> Vec<u32> {
        let types = self.values.iter().filter(|(k, v)| k.contains("type") && *v >= crate::fw_fx::NUM_BASE as f32 && *v < 16_777_216.0 && v.fract() == 0.0);
        let mut out: Vec<u32> = types.map(|(_, v)| *v as u32).collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// The slot a key refers to: its value (missing: the default, slot 1), if a whole number 0..=100.
    pub fn slot_ref(&self, key: &str) -> Option<u32> {
        let v = self.values.iter().find(|(k, _)| k == key).map_or(0.0, |(_, v)| *v);
        (v.is_finite() && v >= 0.0 && v <= M_USB as f32 && v.fract() == 0.0).then_some(v as u32)
    }

    /// Point `key` (and its scened copies that pointed at the same slot) at slot `new` (0-based).
    pub fn remap(&mut self, key: &str, old: u32, new: usize) {
        let mut found = false;
        for (k, v) in self.values.iter_mut() {
            if k == key {
                *v = new as f32;
                found = true;
            } else if k.len() == key.len() + 1 && k.ends_with(key) && matches!(k.as_bytes()[0], b'2'..=b'4') && *v == old as f32 {
                *v = new as f32;
            }
        }
        if !found && new != 0 {
            self.values.push((key.to_owned(), new as f32));
        }
    }

    /// Checks on a preset from a file: what the firmware could have written.
    fn check(&self) -> Result<(), String> {
        if self.values.len() > PRESET_MAX {
            return Err(format!("“{}” has {} values (at most {PRESET_MAX})", self.name, self.values.len()));
        }
        if self.name.len() >= PRESET_NAME || !self.name.bytes().all(|b| (32..127).contains(&b)) {
            return Err(format!("the preset name “{}” isn't one the pedal can hold", self.name));
        }
        for (k, v) in &self.values {
            if k.is_empty() || k.len() >= PRESET_KEY || !k.bytes().all(|b| (33..127).contains(&b)) {
                return Err(format!("“{}” has a value named “{k}”, which the pedal can't hold", self.name));
            }
            if !v.is_finite() {
                return Err(format!("“{}” has a value {k} that isn't a number", self.name));
            }
        }
        Ok(())
    }
}

// ───────────────────────────── slot images ─────────────────────────────

#[derive(Clone, Debug, PartialEq)]
pub struct SlotHeader {
    pub kind: Kind,
    pub payload_len: u32,
    pub payload_crc: u32,
    pub name: String,
}

/// slots.c parse_header: None when the slot is empty (no valid header of this kind).
pub fn parse_header(kind: Kind, h: &[u8]) -> Option<SlotHeader> {
    if h.len() < SLOT_HDR || &h[..4] != b"OSSB" || rd32(h, 4) != 1 || rd32(h, 8) != kind_code(kind) {
        return None;
    }
    let payload_len = rd32(h, 12);
    if payload_len == 0 || payload_len as usize > slot_capacity(kind) - SLOT_HDR {
        return None;
    }
    Some(SlotHeader { kind, payload_len, payload_crc: rd32(h, 16), name: cstr(&h[24..24 + 47]) })
}

/// A whole slot image (header + payload): valid, its payload's CRC right, small enough to upload.
pub fn check_image(kind: Kind, img: &[u8]) -> Result<SlotHeader, String> {
    let what = match kind {
        Kind::Nam => "NAM model",
        Kind::Ir => "IR",
    };
    let h = parse_header(kind, img).ok_or_else(|| format!("its {what} isn't a slot image of that kind"))?;
    if img.len() != SLOT_HDR + h.payload_len as usize {
        return Err(format!("its {what} “{}” is {} bytes, its header says {}", h.name, img.len(), SLOT_HDR + h.payload_len as usize));
    }
    if crc32(&img[SLOT_HDR..]) != h.payload_crc {
        return Err(format!("its {what} “{}” is damaged (its CRC differs)", h.name));
    }
    if img.len() > UPLOAD_MAX {
        return Err(format!("its {what} “{}” is too large to send to the pedal", h.name));
    }
    Ok(h)
}

// ───────────────────────────── the files ─────────────────────────────

/// A model or IR a preset uses, in the file.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SlotRef {
    /// The .osslot in the zip.
    pub file: String,
    pub name: String,
    /// 8 hex digits.
    pub payload_crc: String,
    pub payload_len: u32,
    /// Its slot on the pedal it came from (1-based).
    pub slot: usize,
}

/// One preset in a file.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PresetEntry {
    /// Its number on the pedal it came from (1-based).
    pub number: Option<usize>,
    pub name: String,
    /// Every entry, in order: [key, value] (a list, not an object: the CC map's keys repeat).
    pub values: Vec<(String, f32)>,
    pub nam: Option<SlotRef>,
    pub ir: Option<SlotRef>,
    /// Build 139: the second Amp's model and the second Cab's IR (absent: not in the chain, or an older export).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nam2: Option<SlotRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ir2: Option<SlotRef>,
    /// What wasn't included and why.
    #[serde(default)]
    pub notes: Vec<String>,
}

impl PresetEntry {
    pub fn preset(&self) -> Preset {
        Preset { name: self.name.clone(), values: self.values.clone() }
    }
    /// Its slot references, in SLOT_KEYS order.
    pub fn refs(&self) -> [&Option<SlotRef>; 4] {
        [&self.nam, &self.ir, &self.nam2, &self.ir2]
    }
}

/// `preset.json` (.ospreset).
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct OneFile {
    format: u32,
    exported: String,
    firmware: Option<String>,
    #[serde(flatten)]
    preset: PresetEntry,
}

/// `presets.json` (.ospresets).
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct ManyFile {
    format: u32,
    exported: String,
    firmware: Option<String>,
    presets: Vec<PresetEntry>,
}

/// The name of a model's file in the zip.
pub fn slot_file(kind: Kind, payload_crc: u32, single: bool) -> String {
    if single { format!("{}.osslot", kind_word(kind)) } else { format!("slots/{}-{payload_crc:08x}.osslot", kind_word(kind)) }
}

#[cfg(test)]
pub fn slot_ref(kind: Kind, h: &SlotHeader, slot: usize, single: bool) -> SlotRef {
    slot_ref_in(slot_file(kind, h.payload_crc, single), h, slot)
}

/// A slot reference to the file `file` in the export.
pub fn slot_ref_in(file: String, h: &SlotHeader, slot: usize) -> SlotRef {
    SlotRef { file, name: h.name.clone(), payload_crc: format!("{:08x}", h.payload_crc), payload_len: h.payload_len, slot: slot + 1 }
}

/// Write an export: one preset (`single`) or several, with the slot images (zip name -> image).
pub fn write_file(path: &Path, single: bool, presets: &[PresetEntry], images: &BTreeMap<String, Vec<u8>>, firmware: Option<&str>, now: DateTime<Local>) -> Result<(), String> {
    let json = if single {
        serde_json::to_string_pretty(&OneFile { format: FORMAT, exported: now.to_rfc3339(), firmware: firmware.map(str::to_owned), preset: presets[0].clone() })
    } else {
        serde_json::to_string_pretty(&ManyFile { format: FORMAT, exported: now.to_rfc3339(), firmware: firmware.map(str::to_owned), presets: presets.to_vec() })
    }
    .map_err(|e| e.to_string())?;
    let tmp = path.with_extension("part");
    let written = (|| -> Result<(), String> {
        let mut z = zip::ZipWriter::new(fs::File::create(&tmp).map_err(|e| e.to_string())?);
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        z.start_file(if single { "preset.json" } else { "presets.json" }, opts).map_err(|e| e.to_string())?;
        z.write_all(json.as_bytes()).map_err(|e| e.to_string())?;
        for (name, img) in images {
            z.start_file(name.as_str(), opts).map_err(|e| e.to_string())?;
            z.write_all(img).map_err(|e| e.to_string())?;
        }
        z.finish().map_err(|e| e.to_string())?.sync_all().map_err(|e| e.to_string())?;
        fs::rename(&tmp, path).map_err(|e| e.to_string())
    })();
    if let Err(e) = written {
        let _ = fs::remove_file(&tmp);
        return Err(format!("{}: {e}", path.display()));
    }
    Ok(())
}

/// An export file, read and checked throughout.
#[derive(Clone, Debug)]
pub struct Pack {
    pub single: bool,
    pub presets: Vec<PresetEntry>,
    /// zip name -> (header, image)
    pub slots: BTreeMap<String, (SlotHeader, Vec<u8>)>,
}

fn entry(z: &mut zip::ZipArchive<fs::File>, name: &str, max: usize) -> Result<Option<Vec<u8>>, String> {
    let Ok(e) = z.by_name(name) else { return Ok(None) };
    let mut d = Vec::new();
    e.take(max as u64 + 1).read_to_end(&mut d).map_err(|e| format!("{name}: {e}"))?;
    if d.len() > max {
        return Err(format!("{name} is too large"));
    }
    Ok(Some(d))
}

/// Read a .ospreset / .ospresets and check everything in it before anything goes to a pedal.
pub fn read_file(path: &Path) -> Result<Pack, String> {
    let mut f = fs::File::open(path).map_err(|e| format!("can't be read: {e}"))?;
    // SORAN's firmware's presets (backup.rs) have the same extension, but are JSON
    let mut first = [0u8; 1];
    if f.read(&mut first).is_ok_and(|n| n == 1) && first[0] == b'{' {
        return Err("it was made with SORAN's firmware. Presets from SORAN's firmware can't be converted for Open Stomp, so make the sound again on Open Stomp.".into());
    }
    f.rewind().map_err(|e| format!("can't be read: {e}"))?;
    let mut z = zip::ZipArchive::new(f).map_err(|e| format!("not a preset export (not a zip: {e})"))?;
    let (single, presets) = if let Some(j) = entry(&mut z, "preset.json", 1 << 20)? {
        let one: OneFile = serde_json::from_slice(&j).map_err(|e| format!("its preset.json can't be read: {e}"))?;
        if one.format != FORMAT {
            return Err(format!("format {} (this Manager reads format {FORMAT})", one.format));
        }
        (true, vec![one.preset])
    } else if let Some(j) = entry(&mut z, "presets.json", 16 << 20)? {
        let many: ManyFile = serde_json::from_slice(&j).map_err(|e| format!("its presets.json can't be read: {e}"))?;
        if many.format != FORMAT {
            return Err(format!("format {} (this Manager reads format {FORMAT})", many.format));
        }
        (false, many.presets)
    } else {
        return Err("not a preset export (no preset.json or presets.json)".into());
    };
    if presets.is_empty() || presets.len() > PRESET_COUNT {
        return Err(format!("it holds {} presets", presets.len()));
    }
    let mut numbers = std::collections::BTreeSet::new();
    let mut slots = BTreeMap::new();
    for p in &presets {
        p.preset().check()?;
        if let Some(n) = p.number
            && (!(1..=PRESET_COUNT).contains(&n) || !numbers.insert(n))
        {
            return Err(format!("“{}” has the number {n}, which is out of range or used twice", p.name));
        }
        for ((kind, _, _), r) in SLOT_KEYS.iter().zip(p.refs()) {
            let kind = *kind;
            let Some(r) = r else { continue };
            if r.slot == 0 || !is_slot(r.slot - 1) {
                return Err(format!("“{}” refers to slot {}", p.name, r.slot));
            }
            if !slots.contains_key(&r.file) {
                let img = entry(&mut z, &r.file, UPLOAD_MAX)?.ok_or_else(|| format!("{} is missing", r.file))?;
                let h = check_image(kind, &img).map_err(|e| format!("“{}”: {e}", p.name))?;
                slots.insert(r.file.clone(), (h, img));
            }
            let (h, _) = &slots[&r.file];
            if h.kind != kind || format!("{:08x}", h.payload_crc) != r.payload_crc || h.payload_len != r.payload_len {
                return Err(format!("“{}”: {} isn't the model the preset names", p.name, r.file));
            }
        }
    }
    Ok(Pack { single, presets, slots })
}

// ───────────────────────────── importing: the plan ─────────────────────────────

/// Where the presets go: the empty numbers (in order), the numbers they had, or (one preset) this number (0-based).
#[derive(Deserialize, Serialize, Clone, Copy, Debug, PartialEq)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ImportMode {
    Empty,
    Same,
    At { preset: usize },
}

/// A model or IR the import needs, and the slot it uses on this pedal.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanSlot {
    pub kind: Kind,
    pub name: String,
    pub file: String,
    /// An identical model is already in `slot`; otherwise it goes into the empty `slot`.
    pub reuse: bool,
    /// 1-based.
    pub slot: usize,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanPreset {
    pub name: String,
    pub from: Option<usize>,
    /// 1-based.
    pub to: usize,
    /// The preset there now, replaced.
    pub replaces: Option<String>,
    /// Indexes into `slots`.
    pub nam: Option<usize>,
    pub ir: Option<usize>,
    /// Build 139: the second Amp's model and the second Cab's IR.
    pub nam2: Option<usize>,
    pub ir2: Option<usize>,
    pub notes: Vec<String>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ImportPlan {
    pub file: String,
    pub single: bool,
    pub mode: ImportMode,
    pub presets: Vec<PlanPreset>,
    pub slots: Vec<PlanSlot>,
    /// Why it can't go ahead (nothing is written then).
    pub problem: Option<String>,
    /// ... because the storage has no room for its models and IRs: the bytes they take.
    pub short: Option<u32>,
}

impl ImportPlan {
    pub fn replaces(&self) -> usize {
        self.presets.iter().filter(|p| p.replaces.is_some()).count()
    }
}

/// Work out what an import does on a pedal with these presets and slots (None: empty; a header: used).
pub fn plan(pack: &Pack, file: &str, presets: &[Option<String>], nam: &[Option<SlotHeader>], ir: &[Option<SlotHeader>], mode: ImportMode) -> ImportPlan {
    let mut out = ImportPlan { file: file.into(), single: pack.single, mode, presets: Vec::new(), slots: Vec::new(), problem: None, short: None };
    let mut problems = Vec::new();
    // where each preset goes
    let targets: Vec<Option<usize>> = match mode {
        ImportMode::At { preset } if pack.presets.len() == 1 && preset < presets.len() => vec![Some(preset)],
        ImportMode::At { .. } => {
            problems.push("Choose a preset number for this preset.".to_string());
            vec![None; pack.presets.len()]
        }
        ImportMode::Same => pack.presets.iter().map(|p| p.number.map(|n| n - 1).filter(|&n| n < presets.len())).collect(),
        ImportMode::Empty => {
            let mut free = (0..presets.len()).filter(|&i| presets[i].is_none());
            pack.presets.iter().map(|_| free.next()).collect()
        }
    };
    let missing = targets.iter().filter(|t| t.is_none()).count();
    if missing > 0 && problems.is_empty() {
        problems.push(match mode {
            ImportMode::Empty => format!(
                "The pedal has {} empty preset numbers; the file holds {} presets. Delete some presets, or put them at the numbers they had.",
                presets.iter().filter(|p| p.is_none()).count(),
                pack.presets.len()
            ),
            _ => format!("{missing} presets in the file have no number to go to."),
        });
    }
    // the models: reuse an identical one, else the first empty slot
    let mut taken: [Vec<Option<()>>; 2] = [nam, ir].map(|l| l.iter().map(|x| x.as_ref().map(|_| ())).collect());
    let mut by_file: BTreeMap<String, usize> = BTreeMap::new();
    let mut slot_for = |file: &str, out: &mut ImportPlan, problems: &mut Vec<String>| -> Option<usize> {
        if let Some(&i) = by_file.get(file) {
            return Some(i);
        }
        let (h, _) = &pack.slots[file];
        let (list, t) = match h.kind {
            Kind::Nam => (nam, &mut taken[0]),
            Kind::Ir => (ir, &mut taken[1]),
        };
        let same = list.iter().position(|x| x.as_ref().is_some_and(|x| x.payload_crc == h.payload_crc && x.payload_len == h.payload_len));
        let (reuse, slot) = match same {
            Some(s) => (true, s),
            None => match free_slot(t) {
                Some(s) => {
                    t.resize(t.len().max(s + 1), None);
                    t[s] = Some(());
                    (false, s)
                }
                None => {
                    let what = if h.kind == Kind::Nam { "NAM model" } else { "IR" };
                    problems.push(format!("There's no empty {what} slot for “{}”. Delete a {what} from the pedal first.", h.name));
                    return None;
                }
            },
        };
        out.slots.push(PlanSlot { kind: h.kind, name: h.name.clone(), file: file.into(), reuse, slot: slot + 1 });
        by_file.insert(file.into(), out.slots.len() - 1);
        Some(out.slots.len() - 1)
    };
    for (p, t) in pack.presets.iter().zip(&targets) {
        let [nam, ir, nam2, ir2] = p.refs().map(|r| r.as_ref().and_then(|r| slot_for(&r.file, &mut out, &mut problems)));
        out.presets.push(PlanPreset {
            name: p.name.clone(),
            from: p.number,
            to: t.map_or(0, |t| t + 1),
            replaces: t.and_then(|t| presets[t].clone()),
            nam,
            ir,
            nam2,
            ir2,
            notes: p.notes.clone(),
        });
    }
    // the images, built now so a preset that can't hold its remapped values stops it before anything is written
    if problems.is_empty() {
        for (i, _) in pack.presets.iter().enumerate() {
            if let Err(e) = preset_for(pack, &out, i).and_then(|p| p.image()) {
                problems.push(format!("“{}”: {e}", pack.presets[i].name));
            }
        }
    }
    out.problem = problems.first().cloned();
    out
}

/// Preset `i` of the pack with its model and IR pointed at their slots on this pedal.
pub fn preset_for(pack: &Pack, plan: &ImportPlan, i: usize) -> Result<Preset, String> {
    let e = &pack.presets[i];
    let pp = &plan.presets[i];
    let mut p = e.preset();
    for (((_, key, _), r), s) in SLOT_KEYS.iter().zip(e.refs()).zip([pp.nam, pp.ir, pp.nam2, pp.ir2]) {
        if let (Some(r), Some(s)) = (r, s) {
            p.remap(key, r.slot as u32 - 1, plan.slots[s].slot - 1);
        }
    }
    Ok(p)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::fw_convert::slot_image;

    /// A preset image put together by hand from presets.h's description (not with `Preset::image`).
    fn by_hand(name: &str, entries: &[(&str, f32)]) -> Vec<u8> {
        let mut body = Vec::new();
        let mut nm = [0u8; 24];
        nm[..name.len()].copy_from_slice(name.as_bytes());
        body.extend(nm);
        for (k, v) in entries {
            let mut kk = [0u8; 16];
            kk[..k.len()].copy_from_slice(k.as_bytes());
            body.extend(kk);
            body.extend(v.to_le_bytes());
        }
        let mut img = b"OSPR".to_vec();
        img.extend(1u32.to_le_bytes());
        img.extend((entries.len() as u32).to_le_bytes());
        img.extend(crc32(&body).to_le_bytes());
        img.extend(body);
        img
    }

    #[test]
    fn the_preset_image_is_the_firmwares() {
        let entries = [("drive", 0.75f32), ("amp_model", 3.0), ("2drive", 0.25), ("@drive", 1031.0), ("@drive", 2055.0), ("cab_ir", 100.0)];
        let img = by_hand("Crunch 2", &entries);
        let p = Preset::parse(&img).unwrap();
        assert_eq!(p.name, "Crunch 2");
        assert_eq!(p.values.len(), 6);
        assert_eq!(p.image().unwrap(), img);
        assert_eq!(p.slot_ref(NAM_KEY), Some(3));
        assert_eq!(p.slot_ref(IR_KEY), Some(M_USB));
        let s = p.sector().unwrap();
        assert_eq!(s.len(), 4096);
        assert!(s[..img.len()] == img[..] && s[img.len()..].iter().all(|&b| b == 0xFF));
        // a known image: "A", no values (crc32 of 24 zero bytes after the name's "A")
        let mut nm = [0u8; 24];
        nm[0] = b'A';
        assert_eq!(rd32(&Preset { name: "A".into(), values: vec![] }.image().unwrap(), 12), crc32(&nm));
        // damaged or empty sectors are no preset; a missing amp_model is slot 1
        let mut bad = img.clone();
        bad[30] ^= 1;
        assert_eq!(Preset::parse(&bad), None);
        assert_eq!(Preset::parse(&[0xFF; 4096]), None);
        assert_eq!(Preset { name: "x".into(), values: vec![] }.slot_ref(NAM_KEY), Some(0));
        assert_eq!(preset_offset(0), 0xF60000);
        assert_eq!(preset_offset(19), 0xF73000);
        assert_eq!(preset_offset(20), 0x3E0000);
        assert_eq!(preset_offset(99), 0x42F000);
        assert_eq!(slot_offset(Kind::Nam, 9), 0xF04000);
        assert_eq!(slot_offset(Kind::Ir, 10), 0x2A0000);
        assert_eq!(slot_offset(Kind::Ir, 99), 0x680000);
        assert_eq!(slot_offset(Kind::Nam, 50), 0x430000);
    }

    /// Keys this Manager doesn't know (from newer firmware) go through a sector, an export file and an import unchanged
    /// and in order (#31): the Manager never drops what it can't read.
    #[test]
    fn keys_the_manager_doesnt_know_are_kept() {
        let values: Vec<(String, f32)> = [("drive", 0.5f32), ("delay_side", 1.0), ("2delay_side", 2.0), ("mod_stmono", 1.0), ("zz_future", -3.25), ("amp_model", 0.0)]
            .iter()
            .map(|(k, v)| (k.to_string(), *v))
            .collect();
        let p = Preset { name: "Future".into(), values: values.clone() };
        assert_eq!(Preset::parse(&p.sector().unwrap()).unwrap(), p);
        let a = model(Kind::Nam, "Amp A", 3, 900);
        let ha = check_image(Kind::Nam, &a).unwrap();
        let entry = PresetEntry { number: Some(1), name: "Future".into(), values: values.clone(), nam: Some(slot_ref(Kind::Nam, &ha, 0, true)), ir: None, nam2: None, ir2: None, notes: vec![] };
        let images: BTreeMap<String, Vec<u8>> = [(slot_file(Kind::Nam, ha.payload_crc, true), a)].into();
        let dir = std::env::temp_dir().join(format!("os-keys-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("future.ospreset");
        write_file(&path, true, &[entry], &images, Some("1.9.0 build 99"), Local::now()).unwrap();
        let pack = read_file(&path).unwrap();
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(pack.presets[0].values, values);
        let plan = plan(&pack, "future.ospreset", &[None], &[None], &[None], ImportMode::Empty);
        assert_eq!(plan.problem, None);
        assert_eq!(preset_for(&pack, &plan, 0).unwrap().values, values, "imported into the same slot: unchanged");
    }

    #[test]
    fn a_preset_from_sorans_firmware_says_why_it_cant_be_imported() {
        let dir = std::env::temp_dir().join(format!("os-stock-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("stock.ospreset");
        fs::write(&path, b"{\n  \"format\": \"x\"}").unwrap();
        let e = read_file(&path).unwrap_err();
        let _ = fs::remove_dir_all(&dir);
        assert!(e.contains("SORAN's firmware can't be converted"), "{e}");
    }

    #[test]
    fn remapping_points_the_model_and_its_scened_copies_at_the_new_slot() {
        let mut p = Preset { name: "x".into(), values: vec![("amp_model".into(), 4.0), ("3amp_model".into(), 4.0), ("3amp_model2".into(), 4.0), ("drive".into(), 4.0)] };
        p.remap(NAM_KEY, 4, 9);
        assert_eq!(p.values.iter().map(|v| v.1).collect::<Vec<_>>(), [9.0, 9.0, 4.0, 4.0]);
        let mut q = Preset { name: "x".into(), values: vec![] };
        q.remap(IR_KEY, 0, 0);
        assert!(q.values.is_empty());
        q.remap(IR_KEY, 0, 7);
        assert_eq!(q.values, [("cab_ir".to_string(), 7.0)]);
    }

    pub fn model(kind: Kind, name: &str, seed: u8, len: usize) -> Vec<u8> {
        let payload: Vec<u8> = (0..len).map(|i| (i as u8).wrapping_mul(seed)).collect();
        slot_image(kind_code(kind), &payload, name, -12.0)
    }

    #[test]
    fn plans_reuse_identical_models_take_empty_slots_and_refuse_when_full() {
        let a = model(Kind::Nam, "Amp A", 3, 9000);
        let b = model(Kind::Ir, "Cab B", 5, 4000);
        let ha = check_image(Kind::Nam, &a).unwrap();
        let hb = check_image(Kind::Ir, &b).unwrap();
        let entry = |n: usize, name: &str| PresetEntry {
            number: Some(n),
            name: name.into(),
            values: vec![("amp_model".into(), 0.0), ("cab_ir".into(), 2.0)],
            nam: Some(slot_ref(Kind::Nam, &ha, 0, false)),
            ir: Some(slot_ref(Kind::Ir, &hb, 2, false)),
            nam2: None,
            ir2: None,
            notes: vec![],
        };
        let pack = Pack {
            single: false,
            presets: vec![entry(1, "One"), entry(5, "Five")],
            slots: [(slot_file(Kind::Nam, ha.payload_crc, false), (ha.clone(), a.clone())), (slot_file(Kind::Ir, hb.payload_crc, false), (hb.clone(), b.clone()))].into(),
        };
        let other = parse_header(Kind::Nam, &model(Kind::Nam, "Other", 7, 100)).unwrap();
        // the pedal: NAM slots 1-2 used (other models), the IR already in slot 4; presets 1 and 2 used
        let nam = vec![Some(other.clone()), Some(other.clone()), None, None];
        let ir = vec![None, None, None, Some(hb.clone())];
        let presets = vec![Some("Mine".to_string()), Some("Mine 2".to_string()), None, None, None];
        let p = plan(&pack, "x.ospresets", &presets, &nam, &ir, ImportMode::Empty);
        assert_eq!(p.problem, None);
        assert_eq!(p.slots.iter().map(|s| (s.reuse, s.slot)).collect::<Vec<_>>(), [(false, 3), (true, 4)]);
        assert_eq!(p.presets.iter().map(|x| (x.to, x.replaces.clone())).collect::<Vec<_>>(), [(3, None), (4, None)]);
        let img = preset_for(&pack, &p, 0).unwrap();
        assert_eq!(img.values, [("amp_model".to_string(), 2.0), ("cab_ir".to_string(), 3.0)]);
        // the same numbers: preset 1 is replaced
        let p = plan(&pack, "x.ospresets", &presets, &nam, &ir, ImportMode::Same);
        assert_eq!(p.problem, None);
        assert_eq!(p.replaces(), 1);
        assert_eq!(p.presets[0].replaces.as_deref(), Some("Mine"));
        assert_eq!(p.presets[1].to, 5);
        // no empty NAM slot: refused
        let full = vec![Some(other.clone()); 4];
        let p = plan(&pack, "x.ospresets", &presets, &full, &ir, ImportMode::Empty);
        assert!(p.problem.unwrap().contains("no empty NAM model slot"));
        // not enough empty preset numbers
        let p = plan(&pack, "x.ospresets", &presets[..3], &nam, &ir, ImportMode::Empty);
        assert!(p.problem.unwrap().contains("1 empty preset numbers"));
    }

    /// Firmware build 139: a preset's second Amp model and second Cab IR go through an export file and an import
    /// remapped to their own slots, apart from the first's; a file without them (older) still reads.
    #[test]
    fn the_second_amp_and_cab_travel_with_the_preset() {
        let a = model(Kind::Nam, "Amp A", 3, 900);
        let a2 = model(Kind::Nam, "Amp B", 9, 800);
        let c2 = model(Kind::Ir, "Cab C", 5, 400);
        let (ha, ha2, hc2) = (check_image(Kind::Nam, &a).unwrap(), check_image(Kind::Nam, &a2).unwrap(), check_image(Kind::Ir, &c2).unwrap());
        let values: Vec<(String, f32)> =
            [("amp_model", 0.0f32), ("amp2_model", 1.0), ("cab2_ir", 4.0), ("pos_amp2", 3.0), ("pos_cab2", 4.0)].iter().map(|(k, v)| (k.to_string(), *v)).collect();
        let (fa, fa2, fc2) = ("nam.osslot".to_string(), "nam2.osslot".to_string(), "ir.osslot".to_string());
        let entry = PresetEntry {
            number: Some(1),
            name: "Two".into(),
            values: values.clone(),
            nam: Some(slot_ref_in(fa.clone(), &ha, 0)),
            ir: None,
            nam2: Some(slot_ref_in(fa2.clone(), &ha2, 1)),
            ir2: Some(slot_ref_in(fc2.clone(), &hc2, 4)),
            notes: vec![],
        };
        let images: BTreeMap<String, Vec<u8>> = [(fa, a), (fa2, a2), (fc2, c2)].into();
        let dir = std::env::temp_dir().join(format!("os-two-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("two.ospreset");
        write_file(&path, true, std::slice::from_ref(&entry), &images, Some("1.1.2 build 139"), Local::now()).unwrap();
        let pack = read_file(&path).unwrap();
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(pack.presets[0], entry);
        // the pedal: NAM slot 1 holds another model, IR slots all empty
        let other = parse_header(Kind::Nam, &model(Kind::Nam, "Other", 7, 100)).unwrap();
        let plan = plan(&pack, "two.ospreset", &[None], &[Some(other), None, None, None], &[None, None], ImportMode::Empty);
        assert_eq!(plan.problem, None);
        assert_eq!(plan.slots.iter().map(|s| (s.kind, s.slot)).collect::<Vec<_>>(), [(Kind::Nam, 2), (Kind::Nam, 3), (Kind::Ir, 1)]);
        let got = preset_for(&pack, &plan, 0).unwrap().values;
        let v = |k: &str| got.iter().find(|x| x.0 == k).unwrap().1;
        assert_eq!((v("amp_model"), v("amp2_model"), v("cab2_ir")), (1.0, 2.0, 0.0));
        // an export from before: no nam2 / ir2
        let json = serde_json::to_string(&PresetEntry { nam2: None, ir2: None, ..entry }).unwrap();
        assert!(!json.contains("nam2") && !json.contains("ir2"));
    }
}
