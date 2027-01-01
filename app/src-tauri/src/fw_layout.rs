//! Where a pedal keeps its models, IRs, fitted filters, effects and shells, for a data backup that goes back onto older firmware.
//!
//! From build 194 (effects and shells) and 195 (the slots too) they share one storage, each anywhere in it (the firmware's
//! drivers/pool.h). Firmware before that has a fixed place for each. [`to_old_layout`] reads what is in a backup's areas and
//! lays it out the old way, here on the computer: every newer firmware finds things there too.

use std::collections::BTreeSet;

use serde::Serialize;

use crate::fw::Kind;
use crate::fw_convert::crc32;
use crate::fw_data::{AREAS, EFFECTS_BUILD, POOL_BUILD, SHARED_BUILD, SHELLS_BUILD, WIDE_BUILD};
use crate::fw_fx::text_at;
use crate::fw_light::LIGHT_OFF;
use crate::fw_presets::{self, Preset, SLOT_COUNT, SLOT_HDR};

/// The first build that lets an item cross the edge of an old place.
pub const FREE_BUILD: u32 = 196;

/// Which way a build stores things: a higher one finds what a lower one stored where it is, not the other way round.
fn layout(build: u32) -> u32 {
    if build >= WIDE_BUILD {
        4
    } else if build >= FREE_BUILD {
        3
    } else if build >= POOL_BUILD {
        2
    } else if build >= SHARED_BUILD {
        1
    } else {
        0
    }
}

/// A backup made on build `made` has to be laid out the old way for a pedal on `build`.
pub fn needs_old_layout(made: u32, build: u32) -> bool {
    layout(build) < layout(made)
}

const SECTOR: usize = 0x1000;
const REC: usize = 64;
/// The shared storage: from, to (flash offsets). Between them: presets, settings, the hidden effects' list, the shells' settings.
/// The last four are build 200's.
const POOL: [(u32, u32); 9] = [
    (0x20_0000, 0x3E_0000), (0x43_0000, 0x68_8000), (0x70_1000, 0x90_0000), (0x92_0000, 0xA8_0000), (0xEE_0000, 0xF5_8000),
    (0x19_0000, 0x20_0000), (0x68_8000, 0x70_0000), (0xA8_0000, 0xE4_0000), (0xF7_4000, 0x100_0000),
];
/// Those that builds 194 to 199 know.
const KNOWN: usize = 5;
/// The areas firmware before build 200 has.
const OLD_AREAS: usize = 3;
const FX_AT: u32 = 0x70_0000;
const FX_PLACE: u32 = 0x8000;
/// Older firmware's places for effects: 1 to 63 (0 has the hidden list).
pub const FX_PLACES: u32 = 63;
const SHELL_AT: u32 = 0x90_0000;
const SHELL_PLACE: u32 = 0x2_0000;
pub const SHELL_PLACES: u32 = 10;

const M_FX: &[u8] = b"FXST";
const M_SHELL: &[u8] = b"SHST";
const M_SLOT: &[u8] = b"SLST";

fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum What {
    Effect,
    Shell,
    Nam,
    Ir,
    Filter,
}

impl What {
    fn label(self) -> &'static str {
        match self {
            What::Effect => "Effect",
            What::Shell => "Shell",
            What::Nam => "NAM model",
            What::Ir => "IR",
            What::Filter => "Fitted filter",
        }
    }
}

/// An item as it is stored.
#[derive(Debug)]
struct Item<'a> {
    what: What,
    /// Where it starts in the flash.
    off: u32,
    /// An effect's or shell's own number, or the slot (0-based).
    num: u32,
    seq: u32,
    file: &'a [u8],
}

impl Item<'_> {
    fn label(&self) -> &'static str {
        self.what.label()
    }

    fn name(&self) -> String {
        match self.what {
            What::Effect if self.file.len() >= 80 => text_at(self.file, 56, 24),
            What::Shell if self.file.len() >= 108 => text_at(self.file, 84, 24),
            What::Nam | What::Ir if self.file.len() >= SLOT_HDR => {
                let what = if self.what == What::Nam { "NAM" } else { "IR" };
                format!("{what} {}: {}", self.num + 1, text_at(self.file, 24, 47))
            }
            What::Nam => format!("NAM {}", self.num + 1),
            What::Ir => format!("IR {}", self.num + 1),
            _ => format!("number {}", self.num),
        }
    }

    /// Its own checksums hold: all of it is there.
    fn whole(&self) -> bool {
        let f = self.file;
        match self.what {
            What::Effect | What::Shell => {
                let mut z = f.to_vec();
                f.len() >= 128 && {
                    z[12..16].fill(0);
                    crc32(&z) == u32_at(f, 12)
                }
            }
            What::Nam => fw_presets::check_image(Kind::Nam, f).is_ok(),
            What::Ir => fw_presets::check_image(Kind::Ir, f).is_ok(),
            What::Filter => f.len() >= 20 && &f[..4] == b"OSLT" && u32_at(f, 8) as usize == f.len() && crc32(&f[16..]) == u32_at(f, 12),
        }
    }
}

/// The backup's bytes at a flash offset (they never run across areas: the parts of the storage don't).
fn at(areas: &[Vec<u8>], off: u32) -> Option<(usize, usize)> {
    AREAS.iter().zip(areas).position(|(&(o, _), d)| off >= o && ((off - o) as usize) < d.len()).map(|a| (a, (off - AREAS[a].0) as usize))
}
fn bytes(areas: &[Vec<u8>], off: u32, len: usize) -> Option<&[u8]> {
    let (a, i) = at(areas, off)?;
    areas[a].get(i..i.checked_add(len)?)
}

/// Older firmware's slot at this address, by its place: the kind and the slot (0-based).
fn place_of(off: u32) -> Option<(Kind, usize)> {
    [Kind::Nam, Kind::Ir].into_iter().find_map(|k| (0..SLOT_COUNT).find(|&i| fw_presets::slot_offset(k, i) == off).map(|i| (k, i)))
}

/// The item that starts at `off`, inside the storage's part that ends at `end` (pool.c look).
fn look(areas: &[Vec<u8>], off: u32, end: u32) -> Option<(Item<'_>, usize)> {
    let room = (end - off) as usize;
    let h = bytes(areas, off, 80)?;
    let (what, num, seq, len, from) = match &h[..4] {
        b"OSSB" => {
            // (without a record: older firmware's, and its place says which slot)
            let (kind, i) = place_of(off)?;
            if u32_at(h, 4) != 1 || u32_at(h, 8) != fw_presets::kind_code(kind) || u32_at(h, 12) == 0 {
                return None;
            }
            (if kind == Kind::Nam { What::Nam } else { What::Ir }, i as u32, 0, (u32_at(h, 12) as usize).checked_add(SLOT_HDR)?, 0)
        }
        b"OSLT" => {
            let (Kind::Nam, i) = place_of(off.checked_sub(LIGHT_OFF)?)? else { return None };
            (What::Filter, i as u32, 0, Some(u32_at(h, 8) as usize).filter(|n| (16..=SECTOR).contains(n))?, 0)
        }
        m if m == M_FX || m == M_SHELL || m == M_SLOT => {
            let sum = u32_at(h, 60);
            if !(m == M_FX && sum == 0) && crc32(&h[..60]) != sum {
                return None; // (cut off while it was written)
            }
            let (num, seq, len) = (u32_at(h, 12), u32_at(h, 40), u32_at(h, 4) as usize);
            let same = u32_at(h, REC + 8) as usize == len && u32_at(h, REC + 12) == u32_at(h, 8);
            // (a slot's number: its low 8 bits, the kind, the rest)
            let slot = (num & 255) | (num >> 16 << 8);
            let (what, num) = match (m, num >> 8 & 255) {
                (M_FX, _) if same => (What::Effect, num),
                (M_SHELL, _) if same => (What::Shell, num),
                (M_SLOT, 3) => (What::Nam, slot),
                (M_SLOT, 4) => (What::Ir, slot),
                (M_SLOT, 5) => (What::Filter, slot),
                _ => return None,
            };
            if matches!(what, What::Nam | What::Ir | What::Filter) && !fw_presets::is_slot(num as usize) {
                return None;
            }
            (what, num, seq, len, REC)
        }
        _ => return None,
    };
    let all = len.checked_add(from).filter(|&n| len > 0 && n <= room && n <= SHELL_PLACE as usize)?;
    Some((Item { what, off, num, seq, file: &bytes(areas, off, all)?[from..] }, all.div_ceil(SECTOR)))
}

/// Everything in the storage, in the order of the addresses.
fn items(areas: &[Vec<u8>]) -> Vec<Item<'_>> {
    let mut out = Vec::new();
    for (from, end) in POOL {
        let mut off = from;
        while off < end {
            match look(areas, off, end) {
                Some((x, n)) => {
                    out.push(x);
                    off += (n * SECTOR) as u32;
                }
                None => off += SECTOR as u32,
            }
        }
    }
    out
}

/// Something of the backup that the older firmware doesn't get.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LeftOut {
    /// "Effect", "Shell", "NAM model", "IR", "Fitted filter".
    pub what: String,
    pub name: String,
    pub why: String,
}

/// What laying a backup out the old way keeps and leaves.
#[derive(Clone, Debug, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub nam: usize,
    pub ir: usize,
    pub filters: usize,
    pub effects: usize,
    pub shells: usize,
    pub left_out: Vec<LeftOut>,
}

/// Every number a preset has that is an installed effect's: the types of its blocks, in every scene.
fn used_effects(areas: &[Vec<u8>]) -> BTreeSet<u32> {
    (0..fw_presets::PRESET_COUNT)
        .filter_map(|i| bytes(areas, fw_presets::preset_offset(i), fw_presets::SECTOR).and_then(Preset::parse))
        .flat_map(|p| p.effects())
        .collect()
}

/// Nothing in these parts of the storage, as far as the areas have them. (Two of build 200's are in areas that firmware before it has too: what
/// was there would be found again after the next update.)
fn clear(areas: &mut [Vec<u8>], parts: &[(u32, u32)]) {
    for &(from, end) in parts {
        if let Some((a, i)) = at(areas, from) {
            let end = (i + (end - from) as usize).min(areas[a].len());
            areas[a][i..end].fill(0xFF);
        }
    }
}

/// Lay a backup out for a pedal on `build`, which stores things another way than the build it was made on ([`needs_old_layout`]).
pub fn for_build(areas: &[Vec<u8>], build: u32) -> (Vec<Vec<u8>>, Report) {
    if build >= FREE_BUILD { into_known(areas) } else { to_old_layout(areas, build) }
}

/// For builds 196 to 199: what build 200 stored where they don't look goes into the room there is where they do. The rest stays.
fn into_known(areas: &[Vec<u8>]) -> (Vec<Vec<u8>>, Report) {
    let inside = |off: u32| POOL[..KNOWN].iter().any(|&(f, e)| off >= f && off < e);
    let all = items(areas);
    let mut out: Vec<Vec<u8>> = areas.iter().take(OLD_AREAS).cloned().collect();
    clear(&mut out, &POOL[KNOWN..]);
    let sectors = |x: &Item| (x.file.len() + REC).div_ceil(SECTOR);
    let taken: BTreeSet<u32> = all.iter().filter(|x| inside(x.off)).flat_map(|x| (0..sectors(x) as u32).map(|k| x.off + k * SECTOR as u32)).collect();
    // the gaps: from, sectors
    let mut gaps: Vec<(u32, usize)> = Vec::new();
    for &(from, end) in &POOL[..KNOWN] {
        let mut new = true;
        for off in (from..end).step_by(SECTOR) {
            match gaps.last_mut() {
                _ if taken.contains(&off) => new = true,
                Some(g) if !new => g.1 += 1,
                _ => {
                    gaps.push((off, 1));
                    new = false;
                }
            }
        }
    }
    let mut report = Report::default();
    let newest = |x: &Item| !all.iter().any(|y| (y.what, y.num) == (x.what, x.num) && y.seq > x.seq && y.whole());
    let mut count = |x: &Item| match x.what {
        What::Nam => report.nam += 1,
        What::Ir => report.ir += 1,
        What::Filter => report.filters += 1,
        What::Effect => report.effects += 1,
        What::Shell => report.shells += 1,
    };
    all.iter().filter(|x| inside(x.off) && newest(x)).for_each(&mut count);
    // (the large ones first, each into the smallest gap that holds it)
    let mut moving: Vec<&Item> = all.iter().filter(|x| !inside(x.off) && newest(x)).collect();
    moving.sort_by_key(|x| std::cmp::Reverse(sectors(x)));
    let mut left_out = Vec::new();
    for x in moving {
        let n = sectors(x);
        let Some(g) = gaps.iter_mut().filter(|g| g.1 >= n).min_by_key(|g| g.1) else {
            left_out.push(LeftOut { what: x.label().into(), name: x.name(), why: "that firmware has less room".into() });
            continue;
        };
        let raw = bytes(areas, x.off, REC + x.file.len()).expect("read from there");
        let (a, i) = at(&out, g.0).expect("inside the areas");
        out[a][i..i + n * SECTOR].fill(0xFF);
        out[a][i..i + raw.len()].copy_from_slice(raw);
        *g = (g.0 + (n * SECTOR) as u32, g.1 - n);
        count(x);
    }
    report.left_out = left_out;
    (out, report)
}

/// Lay a backup's areas out the way firmware before the shared storage does, for a pedal on `build`: each slot, its fitted filter,
/// each effect and shell at a fixed place. Presets, settings and everything else outside the storage stay as they are.
pub fn to_old_layout(areas: &[Vec<u8>], build: u32) -> (Vec<Vec<u8>>, Report) {
    let mut report = Report::default();
    let mut left_out = Vec::new();
    let mut left = |what: &str, name: String, why: &str| left_out.push(LeftOut { what: what.into(), name, why: why.into() });
    let label = What::label;
    // of each thing its newest version that is whole (of two alike the first, as the pedal does)
    let mut all = items(areas);
    all.sort_by(|a, b| (a.what, a.num).cmp(&(b.what, b.num)).then(b.seq.cmp(&a.seq)));
    let mut keep: Vec<Item> = Vec::new();
    let mut list = all.into_iter().peekable();
    while let Some(first) = list.next() {
        let key = (first.what, first.num);
        let name = first.name();
        let mut best = first.whole().then_some(first);
        while let Some(x) = list.next_if(|x| (x.what, x.num) == key) {
            if best.is_none() && x.whole() {
                best = Some(x);
            }
        }
        match best {
            Some(x) => keep.push(x),
            // (a filter has no name of its own, and can be made again: said with its model below)
            None if key.0 != What::Filter => left(label(key.0), name, "it is damaged in the backup"),
            None => {}
        }
    }

    let mut out: Vec<Vec<u8>> = areas.iter().take(OLD_AREAS).cloned().collect();
    clear(&mut out, &POOL);
    let mut put = |off: u32, b: &[u8]| {
        let (a, i) = at(areas, off).expect("inside the areas");
        out[a][i..i + b.len()].copy_from_slice(b);
    };
    let (mut nam, mut ir, mut filters) = (0, 0, 0);
    for x in keep.iter().filter(|x| matches!(x.what, What::Nam | What::Ir)) {
        let kind = if x.what == What::Nam { Kind::Nam } else { Kind::Ir };
        if x.num as usize >= SLOT_COUNT {
            left(label(x.what), x.name(), &format!("that firmware keeps {SLOT_COUNT} at most"));
            continue;
        }
        let place = fw_presets::slot_offset(kind, x.num as usize);
        if x.file.len() > fw_presets::slot_capacity(kind) {
            left(label(x.what), x.name(), "it is larger than a slot of the older firmware");
            continue;
        }
        put(place, x.file);
        *if kind == Kind::Nam { &mut nam } else { &mut ir } += 1;
        let filter = keep.iter().find(|f| x.what == What::Nam && f.what == What::Filter && f.num == x.num);
        // (one made for another model is no use to this one)
        let Some(f) = filter.filter(|f| u32_at(f.file, 16) == u32_at(x.file, 16)) else { continue };
        if x.file.len() > LIGHT_OFF as usize {
            left(label(What::Filter), x.name(), "its model takes the room older firmware keeps for it");
            continue;
        }
        put(place + LIGHT_OFF, f.file);
        filters += 1;
    }

    // a record as older firmware writes it: an effect's ends in zeros, a shell's in its checksum
    let record = |x: &Item| {
        let id = if x.what == What::Effect { 80 } else { 60 };
        let mut r = [0u8; REC];
        r[..4].copy_from_slice(if x.what == What::Effect { M_FX } else { M_SHELL });
        r[4..8].copy_from_slice(&(x.file.len() as u32).to_le_bytes());
        r[8..12].copy_from_slice(&x.file[12..16]);
        r[12..16].copy_from_slice(&x.num.to_le_bytes());
        r[16..40].copy_from_slice(&x.file[id..id + 24]);
        if x.what == What::Shell {
            r[40..44].copy_from_slice(&x.seq.to_le_bytes());
            let sum = crc32(&r[..60]);
            r[60..].copy_from_slice(&sum.to_le_bytes());
        }
        r
    };
    let used = used_effects(areas);
    for (what, start, place, most, from) in [(What::Effect, FX_AT, FX_PLACE, FX_PLACES, EFFECTS_BUILD), (What::Shell, SHELL_AT, SHELL_PLACE, SHELL_PLACES, SHELLS_BUILD)] {
        let mut these: Vec<&Item> = keep.iter().filter(|x| x.what == what).collect();
        // those presets play first, then by name
        these.sort_by_cached_key(|x| (!used.contains(&x.num), x.name().to_lowercase()));
        let mut going = Vec::new();
        for x in these {
            if build < from {
                left(label(what), x.name(), if what == What::Effect { "that firmware has no installed effects" } else { "that firmware has no shells" });
            } else if x.file.len() + REC > place as usize {
                left(label(what), x.name(), "it is larger than a place of the older firmware");
            } else if going.len() as u32 >= most {
                left(label(what), x.name(), &format!("that firmware keeps {most} at most"));
            } else {
                going.push(x);
            }
        }
        going.sort_by_key(|x| x.off); // (in the order they were stored in)
        for (k, x) in (1u32..).zip(&going) {
            put(start + k * place, &record(x));
            put(start + k * place + REC as u32, x.file);
        }
        if what == What::Effect { report.effects = going.len() } else { report.shells = going.len() }
    }
    (report.nam, report.ir, report.filters, report.left_out) = (nam, ir, filters, left_out);
    (out, report)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::fw_data::areas_of;
    use crate::fw_presets::tests::model;

    /// Three areas as a pedal has them with nothing stored; what isn't the storage's filled with a pattern.
    pub fn empty() -> Vec<Vec<u8>> {
        let mut a: Vec<Vec<u8>> = areas_of(196).iter().map(|&(o, l)| (0..l).map(|i| (((o + i) * 31) >> 3) as u8).collect()).collect();
        for &(from, end) in &POOL[..KNOWN] {
            let (k, i) = at(&a, from).unwrap();
            a[k][i..i + (end - from) as usize].fill(0xFF);
        }
        a
    }
    pub fn write(a: &mut [Vec<u8>], off: u32, b: &[u8]) {
        let (k, i) = at(a, off).unwrap();
        a[k][i..i + b.len()].copy_from_slice(b);
    }
    /// An item with its record, as build 196 stores it.
    #[allow(clippy::too_many_arguments)]
    pub fn store(a: &mut [Vec<u8>], off: u32, magic: &[u8], num: u32, crc: u32, id: &str, seq: u32, file: &[u8]) {
        let mut r = [0u8; REC];
        r[..4].copy_from_slice(magic);
        for (o, v) in [(4, file.len() as u32), (8, crc), (12, num), (40, seq), (44, crc32(file))] {
            r[o..o + 4].copy_from_slice(&v.to_le_bytes());
        }
        r[16..16 + id.len()].copy_from_slice(id.as_bytes());
        let sum = crc32(&r[..60]);
        r[60..].copy_from_slice(&sum.to_le_bytes());
        write(a, off, &r);
        write(a, off + 64, file);
    }
    pub fn slot(a: &mut [Vec<u8>], off: u32, kind: u32, i: u32, seq: u32, img: &[u8]) {
        store(a, off, M_SLOT, kind << 8 | i, u32_at(img, 16), "", seq, img);
    }
    pub fn effect(a: &mut [Vec<u8>], off: u32, id: &str, name: &str, size: usize, seq: u32) -> Vec<u8> {
        let f = crate::fw_fx::tests::file(id, name, crate::fw_fx::K_OD, 1, 0, &[], size);
        store(a, off, M_FX, crate::fw_fx::number(id), u32_at(&f, 12), id, seq, &f);
        f
    }
    fn shell(a: &mut [Vec<u8>], off: u32, id: &str, name: &str, size: usize, seq: u32) -> Vec<u8> {
        let mut f = vec![7u8; size];
        f[..192].fill(0);
        f[..4].copy_from_slice(b"OSSH");
        f[8..12].copy_from_slice(&(size as u32).to_le_bytes());
        f[60..60 + id.len()].copy_from_slice(id.as_bytes());
        f[84..84 + name.len()].copy_from_slice(name.as_bytes());
        let c = crc32(&f);
        f[12..16].copy_from_slice(&c.to_le_bytes());
        store(a, off, M_SHELL, crate::fw_fx::number(id), c, id, seq, &f);
        f
    }
    fn filter(img: &[u8], len: usize) -> Vec<u8> {
        let mut f = vec![9u8; len];
        f[..4].copy_from_slice(b"OSLT");
        f[4..8].copy_from_slice(&1u32.to_le_bytes());
        f[8..12].copy_from_slice(&(len as u32).to_le_bytes());
        f[16..20].copy_from_slice(&img[16..20]);
        let c = crc32(&f[16..]);
        f[12..16].copy_from_slice(&c.to_le_bytes());
        f
    }
    fn get(a: &[Vec<u8>], off: u32, len: usize) -> &[u8] {
        bytes(a, off, len).unwrap()
    }
    /// Outside the storage the two are the same, byte for byte.
    fn rest_same(a: &[Vec<u8>], b: &[Vec<u8>]) {
        for (k, &(o, _)) in AREAS.iter().enumerate().take(a.len()) {
            for (i, (x, y)) in a[k].chunks(SECTOR).zip(b[k].chunks(SECTOR)).enumerate() {
                let off = o + (i * SECTOR) as u32;
                assert!(x == y || POOL.iter().any(|&(f, e)| off >= f && off < e), "{off:#x} changed");
            }
        }
    }

    #[test]
    fn everything_goes_to_its_old_place() {
        let mut a = empty();
        // slots: at an old place without a record; anywhere, across old places' edges; two versions; for the last slot
        let bare = model(Kind::Nam, "Bare", 1, 7000);
        write(&mut a, fw_presets::slot_offset(Kind::Nam, 4), &bare);
        write(&mut a, fw_presets::slot_offset(Kind::Nam, 4) + LIGHT_OFF, &filter(&bare, 2000));
        let (old, new) = (model(Kind::Nam, "Old", 2, 7000), model(Kind::Nam, "New", 3, 7100));
        write(&mut a, fw_presets::slot_offset(Kind::Nam, 60), &old);
        slot(&mut a, 0x70_7000, 3, 60, 9, &new); // (over the edge of two effects' places)
        slot(&mut a, 0x20_3000, 5, 60, 10, &filter(&new, 4096));
        let cab = model(Kind::Ir, "Cab", 4, 16_400);
        slot(&mut a, 0xA0_1000, 4, 99, 11, &cab);
        let (v1, v2) = (model(Kind::Ir, "Cab v1", 5, 9000), model(Kind::Ir, "Cab v2", 6, 9000));
        slot(&mut a, 0x44_1000, 4, 0, 13, &v2);
        slot(&mut a, 0x45_1000, 4, 0, 12, &v1);
        // a filter made for another model
        let other = model(Kind::Nam, "Other", 7, 7000);
        slot(&mut a, 0x46_0000, 3, 7, 14, &other);
        slot(&mut a, 0x46_3000, 5, 7, 15, &filter(&new, 1000));
        // effects and shells, in the slots' part and in their own
        let fuzz = effect(&mut a, 0x3D_9000, "a.fuzz", "Fuzz", 20_000, 16);
        let echo = effect(&mut a, 0x70_3000, "a.echo", "Echo", 5000, 17);
        let stage = shell(&mut a, 0x50_0000, "a.stage", "Stage", 100_000, 18);

        let (b, r) = to_old_layout(&a, 190);
        assert_eq!((r.nam, r.ir, r.filters, r.effects, r.shells), (3, 2, 2, 2, 1));
        assert_eq!(r.left_out, []);
        rest_same(&a, &b);
        for (k, i, img) in [(Kind::Nam, 4, &bare), (Kind::Nam, 60, &new), (Kind::Nam, 7, &other), (Kind::Ir, 99, &cab), (Kind::Ir, 0, &v2)] {
            assert_eq!(get(&b, fw_presets::slot_offset(k, i), img.len()), img);
        }
        assert_eq!(get(&b, fw_presets::slot_offset(Kind::Nam, 60) + LIGHT_OFF, 4096), filter(&new, 4096));
        assert_eq!(get(&b, fw_presets::slot_offset(Kind::Nam, 4) + LIGHT_OFF, 2000), filter(&bare, 2000));
        assert_eq!(get(&b, fw_presets::slot_offset(Kind::Nam, 7) + LIGHT_OFF, 4), [0xFF; 4]);
        // (in the order they were stored in)
        for (k, id, f) in [(1, "a.fuzz", &fuzz), (2, "a.echo", &echo)] {
            let rec = get(&b, FX_AT + k * FX_PLACE, 64);
            assert_eq!((&rec[..4], u32_at(rec, 4) as usize, &rec[8..12], u32_at(rec, 12)), (M_FX, f.len(), &f[12..16], crate::fw_fx::number(id)));
            assert_eq!(&rec[16..16 + id.len()], id.as_bytes());
            assert!(rec[40..].iter().all(|&x| x == 0));
            assert_eq!(get(&b, FX_AT + k * FX_PLACE + 64, f.len()), f);
        }
        let rec = get(&b, SHELL_AT + SHELL_PLACE, 64);
        assert!(&rec[..4] == M_SHELL && u32_at(rec, 40) == 18 && u32_at(rec, 60) == crc32(&rec[..60]));
        assert_eq!(get(&b, SHELL_AT + SHELL_PLACE + 64, stage.len()), stage);
        // nothing else is in it
        assert_eq!(items(&b).len(), 5 + 2 + 2 + 1);
        // laid out again it is the same: older firmware's way is one of the storage's
        let (c, again) = to_old_layout(&b, 190);
        assert!(c == b && again == r);
    }

    /// Build 200 stores things in more places; on 196 to 199 they go where that firmware looks.
    #[test]
    fn what_is_past_what_build_199_knows_moves_in() {
        let mut a = empty();
        a.extend(AREAS[3..].iter().map(|x| vec![0xFF; x.1 as usize]));
        let (near, far, tail) = (model(Kind::Nam, "Near", 1, 7000), model(Kind::Nam, "Far", 2, 7100), model(Kind::Ir, "Tail", 3, 16_400));
        slot(&mut a, 0x20_0000, 3, 0, 1, &near);
        slot(&mut a, 0xB0_0000, 3, 5, 2, &far);
        slot(&mut a, 0xFF_0000, 4, 7, 3, &tail);
        slot(&mut a, 0x19_0000, 3, 0, 0, &model(Kind::Nam, "Older", 4, 7000)); // (an older version of one that stays)
        let fuzz = effect(&mut a, 0x69_0000, "a.fuzz", "Fuzz", 20_000, 4);
        let (b, r) = for_build(&a, 199);
        assert_eq!((b.len(), r.nam, r.ir, r.effects, r.left_out.len()), (3, 2, 1, 1, 0));
        let got = items(&b);
        assert!(got.iter().all(|x| x.whole()) && got.len() == 4);
        let file = |what, num| got.iter().find(|x| x.what == what && x.num == num).map(|x| x.file);
        assert_eq!([file(What::Nam, 0), file(What::Nam, 5), file(What::Ir, 7), file(What::Effect, crate::fw_fx::number("a.fuzz"))], [Some(&near[..]), Some(&far[..]), Some(&tail[..]), Some(&fuzz[..])]);
        // and for firmware with fixed places, from all of them
        let (b, r) = for_build(&a, 190);
        assert_eq!((b.len(), r.nam, r.ir, r.effects, r.left_out.len()), (3, 2, 1, 1, 0));
        assert_eq!(get(&b, fw_presets::slot_offset(Kind::Nam, 5), far.len()), far);
        // no room: said
        for i in 0..520u32 {
            shell(&mut a, 0xA8_0000 + i % 29 * 0x2_0000, &format!("s.{}", i % 29), &format!("S{:02}", i % 29), 130_000, 10 + i);
        }
        for (i, (from, end)) in POOL[..KNOWN].iter().enumerate() {
            for (k, off) in (*from..*end - 0x8000).step_by(0x9000).enumerate() {
                slot(&mut a, off, 4, 20 + (i * 600 + k) as u32 % 200, 600 + (i * 600 + k) as u32, &tail);
            }
        }
        let (_, r) = for_build(&a, 199);
        assert!(r.left_out.iter().filter(|l| l.what == "Shell" && l.why.contains("less room")).count() == 29, "{}", r.left_out.len());
    }

    #[test]
    fn what_older_firmware_cant_have_is_said() {
        let mut a = empty();
        // 66 effects: the ones a preset plays (one only in a scene) stay, the last by name don't
        for i in 0..66u32 {
            effect(&mut a, 0x20_0000 + i * 0x3000, &format!("e.{i}"), &format!("E{i:02}"), 9000, i + 1);
        }
        let p = Preset { name: "P".into(), values: vec![("mod_type".into(), crate::fw_fx::number("e.65") as f32), ("3od_type".into(), crate::fw_fx::number("e.64") as f32), ("od_type".into(), 3.0)] };
        write(&mut a, fw_presets::preset_offset(30), &p.sector().unwrap());
        for i in 0..11u32 {
            shell(&mut a, 0x92_0000 + i * 0x1_0000, &format!("s.{i}"), &format!("S{i:02}"), 40_000, 100 + i);
        }
        let big = model(Kind::Nam, "Big", 1, 15_000);
        slot(&mut a, 0x50_0000, 3, 2, 200, &big);
        // build 199: numbers past 100, also past a byte
        slot(&mut a, 0x50_8000, 4, 150, 201, &model(Kind::Ir, "Far", 2, 2000));
        store(&mut a, 0x50_A000, M_SLOT, 3 << 8 | (300 & 255) | 1 << 16, 0, "", 202, &model(Kind::Nam, "Farther", 3, 2000));
        slot(&mut a, 0x50_4000, 5, 2, 201, &filter(&big, 900));
        // damaged: a model with an older whole version, and one without
        let (good, mut bad) = (model(Kind::Nam, "Good", 2, 7000), model(Kind::Nam, "Bad", 3, 7000));
        bad[3000] ^= 1;
        slot(&mut a, 0x51_0000, 3, 5, 202, &good);
        slot(&mut a, 0x51_3000, 3, 5, 203, &bad);
        slot(&mut a, 0x51_6000, 3, 6, 204, &bad);

        let (b, r) = to_old_layout(&a, 190);
        assert_eq!((r.nam, r.filters, r.effects, r.shells), (2, 0, 63, 10));
        let said: Vec<(&str, &str)> = r.left_out.iter().map(|l| (l.what.as_str(), l.name.as_str())).collect();
        assert_eq!(said, [("NAM model", "NAM 7: Bad"), ("Fitted filter", "NAM 3: Big"), ("NAM model", "NAM 301: Farther"), ("IR", "IR 151: Far"), ("Effect", "E61"), ("Effect", "E62"), ("Effect", "E63"), ("Shell", "S10")]);
        assert!(r.left_out[2].why.contains("100 at most") && r.left_out[4].why.contains("63 at most") && r.left_out[0].why.contains("damaged"));
        assert_eq!(get(&b, fw_presets::slot_offset(Kind::Nam, 5), good.len()), good);
        assert_eq!(get(&b, fw_presets::preset_offset(30), 4096), p.sector().unwrap());
        // before shells, and before effects
        let (b, r) = to_old_layout(&a, 100);
        assert_eq!((r.effects, r.shells, r.left_out.iter().filter(|l| l.what == "Shell").count()), (63, 0, 11));
        assert!(get(&b, 0x92_0000, 0x16_0000).iter().all(|&x| x == 0xFF));
        let (_, r) = to_old_layout(&a, 70);
        assert_eq!((r.nam, r.effects, r.left_out.iter().filter(|l| l.what == "Effect").count()), (2, 0, 66));
    }

    #[test]
    fn records_cut_short_or_nonsense_are_nothing() {
        let mut a = empty();
        effect(&mut a, 0x20_0000, "a.x", "X", 5000, 1);
        // cut off: the checksum isn't there yet
        let (k, i) = at(&a, 0x20_0000).unwrap();
        a[k][i + 60..i + 64].fill(0xFF);
        // a size past the end of its part, and of 4 GB
        for (off, size) in [(0x3D_F000u32, 9000u32), (0x43_0000, u32::MAX)] {
            let img = model(Kind::Nam, "Y", 1, 100);
            slot(&mut a, off, 3, 1, 2, &img);
            let (k, i) = at(&a, off).unwrap();
            a[k][i + 4..i + 8].copy_from_slice(&size.to_le_bytes());
            let sum = crc32(&a[k][i..i + 60]);
            a[k][i + 60..i + 64].copy_from_slice(&sum.to_le_bytes());
        }
        let (b, r) = to_old_layout(&a, 190);
        assert_eq!(r, Report::default());
        assert_eq!(items(&b).len(), 0);
        assert_eq!([needs_old_layout(196, 195), needs_old_layout(195, 194), needs_old_layout(194, 190), needs_old_layout(190, 77), needs_old_layout(194, 195), needs_old_layout(196, 200), needs_old_layout(200, 199)], [true, true, true, false, false, false, true]);
    }

    /// A real pedal's flash (`STORAGE_DUMP`: 0x200000 to 0x1000000) laid out the old way; `STORAGE_OUT`: written there, the same range.
    #[test]
    #[ignore]
    fn a_real_pedals_storage() {
        let dump = std::fs::read(std::env::var("STORAGE_DUMP").expect("STORAGE_DUMP")).unwrap();
        assert_eq!(dump.len(), 0xE0_0000);
        let a: Vec<Vec<u8>> = AREAS.iter().map(|&(o, l)| dump[(o - 0x20_0000) as usize..(o - 0x20_0000 + l) as usize].to_vec()).collect();
        let before = items(&a);
        let (b, r) = to_old_layout(&a, 190);
        println!("{} items; {} models, {} IRs, {} filters, {} effects, {} shells; left out: {:?}", before.len(), r.nam, r.ir, r.filters, r.effects, r.shells, r.left_out);
        rest_same(&a, &b);
        let find = |l: &[Item], x: &Item| l.iter().any(|y| y.what == x.what && y.num == x.num && y.file == x.file);
        let after = items(&b);
        assert!(after.iter().all(|x| x.whole() && find(&before, x)));
        assert_eq!(after.len(), r.nam + r.ir + r.filters + r.effects + r.shells);
        if let Ok(out) = std::env::var("STORAGE_OUT") {
            let mut d = dump;
            for (&(o, l), x) in AREAS.iter().zip(&b) {
                d[(o - 0x20_0000) as usize..(o - 0x20_0000 + l) as usize].copy_from_slice(x);
            }
            std::fs::write(out, d).unwrap();
        }
    }
}
