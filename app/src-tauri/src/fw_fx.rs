//! Open Stomp effect modules (build 77 on): the `.osfx` file's header, read here to show what a file is before it is
//! sent, and the pedal's `fxlist` / `fxinfo` replies.
//!
//! The file (open-stomp-firmware: firmware/sdk/os/osfx_abi.h, little-endian): a 128-byte header (format 2; format 1
//! had the first 80), the knobs (32 bytes each), then the list knobs' labels (12 bytes each), then code, data and
//! relocations. Its `crc` field is the CRC-32 of the whole file with that field as zero.
//!
//! The commands (analysis/modules-install.md): `fxlist` → `fxlist n=<count> store=<used>/<places> max=<file bytes> format=
//! abi=` (all but the first two optional here), with shared storage (effects and shells in one place, each only as large as
//! its file) also `free=<bytes> big=<bytes>`, `store=`'s second number then only a limit on how many;
//! `fxinfo <i>` → `fxinfo i= num= val= kind= flags= ver= where= size= cost= id= name= author= knobs=<n> k0=... k1=...`,
//! a knob as `<name>,<lo>,<hi>,<def>,<unit>,<taper>,<labels joined by ;>`; strings percent-encoded (any byte outside
//! `A-Za-z0-9._-` as `%XX`). `fxput <len> <crc32>` sends a file as `upload` sends a slot image; `fxdel <num>` deletes an
//! installed module or hides a factory one; `fxrestore` shows every factory module again.

use serde::Serialize;

use crate::fw_convert::crc32;

pub const MAGIC: u32 = 0x5846_534F; // "OSFX"
/// The header of format 2 (format 1: the first 80 bytes).
pub const HEAD: usize = 128;
pub const HEAD_V1: usize = 80;
pub const KNOB: usize = 32;
pub const LABEL: usize = 12;
pub const MAX_KNOBS: usize = 8;
pub const ID_LEN: usize = 24;
/// A preset's type value for an installed module starts here (osfx_number); below it, the firmware's own types.
pub const NUM_BASE: u32 = 0x80_0000;
/// The block kinds as the pedal numbers them (dsp/fx_engine.h K_*): OD/FX, Mod, Delay, Reverb.
pub const K_OD: u8 = 1;
pub const K_MOD: u8 = 5;
pub const K_DLY: u8 = 6;
pub const K_REV: u8 = 7;
/// A module's knob, in its own units.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Knob {
    pub name: String,
    pub lo: f64,
    pub hi: f64,
    pub def: f64,
    /// 0..8: none, %, dB, Hz, ms, cents, semitones, ratio, list (osfx.py UNITS, os::Unit).
    pub unit: u8,
    /// 0 linear, 1 log.
    pub taper: u8,
    /// A list knob's labels (value = index).
    pub labels: Vec<String>,
}

/// One module on the pedal (`fxinfo`).
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Module {
    pub i: usize,
    /// osfx_number of its id: what `fxdel` takes.
    pub num: u32,
    /// What a preset stores as the block's type for it: a factory type's small number (also an installed module that
    /// replaces a factory one, having its id), else `num`. (`val=`; without it, `num`.)
    pub val: u32,
    /// [`K_OD`], [`K_MOD`], [`K_DLY`], [`K_REV`].
    pub kind: u8,
    pub flags: u32,
    pub ver: u32,
    /// "factory", "installed", "hidden" (a factory module deleted: `fxrestore` brings it back) or "replaced" (a factory
    /// module an installed one with its id plays instead of).
    #[serde(rename = "where")]
    pub place: String,
    pub size: u32,
    /// Instructions per 32-sample block (0: not measured).
    pub cost: u32,
    pub id: String,
    pub name: String,
    pub author: String,
    pub knobs: Vec<Knob>,
}

/// The `fxlist` reply: how many modules there are, and the store's room.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Store {
    pub count: usize,
    pub used: u32,
    pub places: u32,
    /// Bytes free in the store (`free=`), if the pedal says.
    pub free: Option<u64>,
    /// The largest file a place takes (`max=`), if the pedal says.
    pub max: Option<u32>,
    /// The module file format and ABI the pedal runs (`format=`, `abi=`), if it says.
    pub format: Option<u32>,
    pub abi: Option<u32>,
    /// Shared storage (`big=`): the largest file that can be installed now, a new version of an installed effect too (its old
    /// one goes last). None: older firmware, with places of a fixed size.
    pub big: Option<u32>,
}

/// Why a file of `size` bytes can't go into shared storage now (`big`: the largest that can; None: older firmware, not asked).
/// `what`: "effect", "shell", "model" or "IR"; `all`: models and IRs share the storage too (build 195).
pub fn no_room(big: Option<u32>, size: u32, what: &str, all: bool) -> Option<String> {
    let big = big.filter(|&b| size > b)?;
    let kb = |n: u32| format!("{:.1} KB", n as f64 / 1024.0);
    let free = if all { "Delete a model, IR, effect or shell first" } else { "Delete an installed effect or shell first" };
    Some(if big == 0 {
        format!("the pedal's storage{} is full. {free}", if all { "" } else { " for effects and shells" })
    } else {
        format!("there isn't enough room on the pedal. It's {}, and the largest {what} that fits now is {}. {free}", kb(size), kb(big))
    })
}

/// The pedal's complaint about an `fxput`, in words.
pub fn why(e: &str) -> String {
    match e.trim_start_matches("fxput").trim() {
        "full" => "there is no room left. Delete an installed effect first".into(),
        e => e.into(),
    }
}

/// `%XX` back to the byte; anything else as it is. Bytes that aren't UTF-8 come out as U+FFFD.
pub fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Some(v) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(v);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The fields of a `key=value ...` line after its first word.
pub(crate) fn fields(line: &str, head: &str) -> Option<Vec<(String, String)>> {
    let rest = line.strip_prefix(head)?.strip_prefix(' ')?;
    Some(rest.split_whitespace().filter_map(|kv| kv.split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect())
}

/// `fxlist n=12 store=1/64 free=2064384`.
pub fn parse_fxlist(line: &str) -> Option<Store> {
    let f = fields(line, "fxlist")?;
    let get = |k: &str| f.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
    let (used, places) = get("store")?.split_once('/')?;
    Some(Store {
        count: get("n")?.parse().ok()?,
        used: used.parse().ok()?,
        places: places.parse().ok()?,
        free: get("free").and_then(|v| v.parse().ok()),
        max: get("max").and_then(|v| v.parse().ok()),
        format: get("format").and_then(|v| v.parse().ok()),
        abi: get("abi").and_then(|v| v.parse().ok()),
        big: get("big").and_then(|v| v.parse().ok()),
    })
}

/// One knob from `fxinfo`: `<name>,<lo>,<hi>,<def>,<unit>,<taper>,<labels joined by ;>`.
fn parse_knob(v: &str) -> Option<Knob> {
    let p: Vec<&str> = v.split(',').collect();
    if p.len() < 6 {
        return None;
    }
    let f = |s: &str| s.parse::<f64>().ok().filter(|x| x.is_finite());
    let labels = p.get(6).filter(|s| !s.is_empty()).map(|s| s.split(';').map(percent_decode).collect()).unwrap_or_default();
    Some(Knob { name: percent_decode(p[0]), lo: f(p[1])?, hi: f(p[2])?, def: f(p[3])?, unit: p[4].parse().ok()?, taper: p[5].parse().ok()?, labels })
}

/// An `fxinfo` reply. None for anything else (an `err`, a `?` from older firmware) or a line missing a field.
pub fn parse_fxinfo(line: &str) -> Option<Module> {
    let f = fields(line, "fxinfo")?;
    let get = |k: &str| f.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
    let n = |k: &str| get(k).and_then(|v| v.parse::<u64>().ok());
    let nknobs = n("knobs").unwrap_or(0) as usize;
    let mut knobs = Vec::new();
    for j in 0..nknobs.min(MAX_KNOBS) {
        knobs.push(parse_knob(get(&format!("k{j}"))?)?);
    }
    let place = get("where")?;
    if !matches!(place, "factory" | "installed" | "hidden" | "replaced") {
        return None;
    }
    let num = n("num")? as u32;
    Some(Module {
        i: n("i")? as usize,
        num,
        val: n("val").map_or(num, |v| v as u32),
        kind: n("kind")? as u8,
        flags: n("flags").unwrap_or(0) as u32,
        ver: n("ver").unwrap_or(0) as u32,
        place: place.to_string(),
        size: n("size").unwrap_or(0) as u32,
        cost: n("cost").unwrap_or(0) as u32,
        id: get("id").map(percent_decode).unwrap_or_default(),
        name: get("name").map(percent_decode).unwrap_or_default(),
        author: get("author").map(percent_decode).unwrap_or_default(),
        knobs,
    })
}

/// A module's number from its id (osfx_number): FNV-1a of the id's bytes (at most 24), in the upper half of 24 bits.
pub fn number(id: &str) -> u32 {
    let mut h: u32 = 2_166_136_261;
    for &b in id.as_bytes().iter().take(ID_LEN) {
        h ^= b as u32;
        h = h.wrapping_mul(16_777_619);
    }
    NUM_BASE | (h & 0x7F_FFFF)
}

/// Is this a module id: `[a-z0-9]` then `[a-z0-9._-]`, at most 24 bytes?
pub fn valid_id(id: &str) -> bool {
    let b = id.as_bytes();
    !b.is_empty()
        && b.len() <= ID_LEN
        && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b.iter().all(|&c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'.' | b'_' | b'-'))
}

/// What a .osfx file is, from its header, and whether it can be installed.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileInfo {
    pub format: u16,
    pub abi: u16,
    pub size: u32,
    /// As the pedal numbers kinds ([`K_OD`] ...); 0: "Other", which no block takes.
    pub kind: u8,
    pub flags: u32,
    pub cost: u32,
    pub name: String,
    pub id: String,
    pub author: String,
    pub version: u16,
    /// What presets will store for it ([`number`] of the id); 0 for a format 1 file (no id).
    pub num: u32,
    pub knobs: Vec<Knob>,
    /// Why it can't be installed (None: it can).
    pub blocked: Option<String>,
}

pub(crate) fn u16_at(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
pub(crate) fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn f32_at(b: &[u8], o: usize) -> f64 {
    f32::from_le_bytes(b[o..o + 4].try_into().unwrap()) as f64
}
/// A zero-padded string field.
pub(crate) fn text_at(b: &[u8], o: usize, len: usize) -> String {
    let s = &b[o..o + len];
    let end = s.iter().position(|&c| c == 0).unwrap_or(len);
    String::from_utf8_lossy(&s[..end]).into_owned()
}

/// Read a .osfx file's header and knobs. Err: not a module file at all; Ok with `blocked`: a module file the pedal
/// won't take (damaged, an older format, a kind no block has).
pub fn inspect(b: &[u8]) -> Result<FileInfo, String> {
    if b.len() < HEAD_V1 || u32_at(b, 0) != MAGIC {
        return Err("not an Open Stomp effect module (.osfx)".into());
    }
    let format = u16_at(b, 4);
    let head = if format >= 2 { HEAD } else { HEAD_V1 };
    if b.len() < head {
        return Err("the file is cut short".into());
    }
    let nknobs = b[53] as usize;
    let nlabels = b[54] as usize;
    let body = head + nknobs * KNOB + nlabels * LABEL;
    if b.len() < body {
        return Err("the file is cut short".into());
    }
    // the header's kind is os::Kind (Drive, Mod, Delay, Reverb, Other); the pedal's lists use the block kinds
    let kind = [K_OD, K_MOD, K_DLY, K_REV].get(b[52] as usize).copied().unwrap_or(0);
    let mut knobs = Vec::new();
    let mut label_at = head + nknobs * KNOB;
    let labels_end = label_at + nlabels * LABEL;
    for j in 0..nknobs {
        let o = head + j * KNOB;
        let n = b[o + 30] as usize;
        let mut labels = Vec::new();
        for _ in 0..n {
            if label_at + LABEL <= labels_end {
                labels.push(text_at(b, label_at, LABEL));
            }
            label_at += LABEL;
        }
        knobs.push(Knob { name: text_at(b, o, 16), lo: f32_at(b, o + 16), hi: f32_at(b, o + 20), def: f32_at(b, o + 24), unit: b[o + 28], taper: b[o + 29], labels });
    }
    let (id, author, version) = if format >= 2 { (text_at(b, 80, ID_LEN), text_at(b, 104, 16), u16_at(b, 120)) } else { (String::new(), String::new(), 0) };
    let size = u32_at(b, 8);
    let mut zeroed = b.to_vec();
    zeroed[12..16].fill(0);
    let blocked = if size as usize != b.len() {
        Some(format!("the file is {} bytes, its header says {size}: it's damaged or cut short", b.len()))
    } else if crc32(&zeroed) != u32_at(b, 12) {
        Some("the file is damaged (its checksum doesn't match)".to_string())
    } else if format < 2 {
        Some("it's in the old module format, without an id: build it again with the current SDK (tools/osfx.py build)".to_string())
    } else if !valid_id(&id) {
        Some(format!("its id “{id}” isn't valid (lower-case letters and digits, then also . _ -, at most 24)"))
    } else if kind == 0 {
        Some("it's of kind Other: no block of the pedal takes it".to_string())
    } else if nknobs > MAX_KNOBS || label_at != labels_end {
        Some("its knobs don't add up: it's damaged".to_string())
    } else {
        None
    };
    Ok(FileInfo {
        format,
        abi: u16_at(b, 6),
        size,
        kind,
        flags: u32_at(b, 48),
        cost: u32_at(b, 44),
        name: text_at(b, 56, 24),
        num: if format >= 2 && valid_id(&id) { number(&id) } else { 0 },
        id,
        author,
        version,
        knobs,
        blocked,
    })
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A knob: name, lo, hi, def, unit, taper, labels.
    pub type KnobSpec<'a> = (&'a str, f32, f32, f32, u8, u8, &'a [&'a str]);
    /// osfx_abi.h OSFX_FLAG_STEREO.
    pub const STEREO: u32 = 2;

    /// A format 2 module file: a header, the knobs and labels, then `code` bytes of "code"; its crc set.
    pub fn file(id: &str, name: &str, kind: u8, version: u16, flags: u32, knobs: &[KnobSpec], code: usize) -> Vec<u8> {
        let nlabels: usize = knobs.iter().map(|k| k.6.len()).sum();
        let mut b = vec![0u8; HEAD];
        b[0..4].copy_from_slice(&MAGIC.to_le_bytes());
        b[4..6].copy_from_slice(&2u16.to_le_bytes());
        b[6..8].copy_from_slice(&2u16.to_le_bytes());
        b[16..20].copy_from_slice(&(code as u32).to_le_bytes());
        b[44..48].copy_from_slice(&5400u32.to_le_bytes());
        b[48..52].copy_from_slice(&flags.to_le_bytes());
        b[52] = kind;
        b[53] = knobs.len() as u8;
        b[54] = nlabels as u8;
        b[56..56 + name.len()].copy_from_slice(name.as_bytes());
        b[80..80 + id.len()].copy_from_slice(id.as_bytes());
        b[104..104 + 4].copy_from_slice(b"jane");
        b[120..122].copy_from_slice(&version.to_le_bytes());
        for k in knobs {
            let mut r = [0u8; KNOB];
            r[..k.0.len()].copy_from_slice(k.0.as_bytes());
            r[16..20].copy_from_slice(&k.1.to_le_bytes());
            r[20..24].copy_from_slice(&k.2.to_le_bytes());
            r[24..28].copy_from_slice(&k.3.to_le_bytes());
            r[28] = k.4;
            r[29] = k.5;
            r[30] = k.6.len() as u8;
            b.extend_from_slice(&r);
        }
        for k in knobs {
            for l in k.6 {
                let mut r = [0u8; LABEL];
                r[..l.len()].copy_from_slice(l.as_bytes());
                b.extend_from_slice(&r);
            }
        }
        b.extend((0..code).map(|i| (i * 31 % 251) as u8));
        let len = b.len() as u32;
        b[8..12].copy_from_slice(&len.to_le_bytes());
        let crc = crc32(&b);
        b[12..16].copy_from_slice(&crc.to_le_bytes());
        b
    }

    pub fn fuzz() -> Vec<u8> {
        file(
            "jane.fuzz-face",
            "Fuzz Face",
            0,
            3,
            STEREO,
            &[("Fuzz", 0.0, 1.0, 0.7, 1, 0, &[]), ("Tone", 200.0, 5000.0, 1200.0, 3, 1, &[]), ("Mode", 0.0, 2.0, 1.0, 8, 0, &["Si", "Ge", "Mix"])],
            300,
        )
    }

    #[test]
    fn percent_decoding() {
        assert_eq!(percent_decode("Fuzz%20Face"), "Fuzz Face");
        assert_eq!(percent_decode("a%2Cb%3Bc%3Dd%25"), "a,b;c=d%");
        assert_eq!(percent_decode("J%C3%BCrgen"), "Jürgen");
        assert_eq!(percent_decode("plain.id_1-2"), "plain.id_1-2");
        // not a %XX: kept as it is
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("%4"), "%4");
        assert_eq!(percent_decode("%zz%41"), "%zzA");
        assert_eq!(percent_decode(""), "");
    }

    #[test]
    fn fxlist_reply() {
        let full = Store { count: 31, used: 2, places: 64, free: Some(2031616), max: None, format: None, abi: None, big: None };
        assert_eq!(parse_fxlist("fxlist n=31 store=2/64 free=2031616"), Some(full));
        assert_eq!(parse_fxlist("fxlist n=0 store=0/64 free=2097152").unwrap().count, 0);
        // the build 77 work in progress
        let wip = parse_fxlist("fxlist n=29 store=0/63 max=32704 format=2 abi=2").unwrap();
        assert_eq!((wip.count, wip.used, wip.places, wip.free, wip.max, wip.format, wip.abi), (29, 0, 63, None, Some(32704), Some(2), Some(2)));
        // shared storage
        let pool = parse_fxlist("fxlist n=91 store=62/256 max=32704 format=2 abi=2 sum=5 free=1363968 big=32704").unwrap();
        assert_eq!((pool.used, pool.places, pool.free, pool.big), (62, 256, Some(1363968), Some(32704)));
        assert_eq!(no_room(wip.big, 1_000_000, "effect", false), None);
        assert_eq!(no_room(Some(8128), 8128, "effect", false), None);
        assert!(no_room(Some(8128), 8129, "effect", false).unwrap().contains("the largest effect that fits now is 7.9 KB"));
        assert!(no_room(Some(0), 1, "effect", false).unwrap().contains("is full"));
        assert!(no_room(Some(0), 1, "IR", true).unwrap().contains("Delete a model, IR, effect or shell first"));
        assert_eq!(parse_fxlist("? fxlist"), None);
        assert_eq!(parse_fxlist("fxlist n=3"), None);
        assert_eq!(parse_fxlist("fxlistx n=3 store=0/64 free=1"), None);
    }

    #[test]
    fn fxinfo_reply() {
        let m = parse_fxinfo(
            "fxinfo i=31 num=8754321 kind=1 flags=2 ver=3 where=installed size=4312 cost=5400 id=jane.fuzz-face name=Fuzz%20Face \
             author=Jane%20Doe knobs=3 k0=Fuzz,0,1,0.7,1,0, k1=Tone,200,5000,1200,3,1, k2=Mode,0,2,1,8,0,Si;Ge;Mix%2C%20both",
        )
        .unwrap();
        assert_eq!((m.i, m.num, m.val, m.kind, m.flags, m.ver), (31, 8754321, 8754321, K_OD, 2, 3));
        assert_eq!((m.place.as_str(), m.size, m.cost), ("installed", 4312, 5400));
        assert_eq!((m.id.as_str(), m.name.as_str(), m.author.as_str()), ("jane.fuzz-face", "Fuzz Face", "Jane Doe"));
        assert_eq!(m.knobs.len(), 3);
        assert_eq!(m.knobs[0], Knob { name: "Fuzz".into(), lo: 0.0, hi: 1.0, def: 0.7, unit: 1, taper: 0, labels: vec![] });
        assert_eq!((m.knobs[1].unit, m.knobs[1].taper, m.knobs[1].hi), (3, 1, 5000.0));
        assert_eq!(m.knobs[2].labels, ["Si", "Ge", "Mix, both"]);

        // a factory module: its small number, no knobs listed, no labels field at all
        let f = parse_fxinfo("fxinfo i=0 num=0 kind=1 flags=0 ver=1 where=factory size=6644 cost=31336 id=os.drive name=Drive author=Open%20Stomp knobs=1 k0=1,0,1,0.5,0,0").unwrap();
        assert_eq!((f.num, f.place.as_str(), f.knobs[0].labels.len()), (0, "factory", 0));
        assert_eq!(parse_fxinfo("fxinfo i=0 num=0 kind=1 where=hidden id=os.drive name=Drive knobs=0").unwrap().place, "hidden");
        // the build 77 work in progress: num is the id's number, val the type value; knob numbers with 3 decimals
        let r = parse_fxinfo(
            "fxinfo i=3 num=9123456 val=0 kind=5 flags=0 ver=2 where=installed size=2300 cost=2100 id=os.chorus name=Chorus%20II \
             author=Jane knobs=1 k0=Rate,0.100,5.000,0.800,3,1,",
        )
        .unwrap();
        assert_eq!((r.num, r.val, r.place.as_str(), r.knobs[0].lo, r.knobs[0].def), (9123456, 0, "installed", 0.1, 0.8));
        assert_eq!(parse_fxinfo("fxinfo i=4 num=9123456 val=0 kind=5 where=replaced id=os.chorus name=Chorus knobs=0").unwrap().place, "replaced");

        // anything else
        assert_eq!(parse_fxinfo("err fxinfo 0..30"), None);
        assert_eq!(parse_fxinfo("? fxinfo 3"), None);
        assert_eq!(parse_fxinfo("fxinfo i=0 num=0 kind=1 where=elsewhere knobs=0"), None);
        assert_eq!(parse_fxinfo("fxinfo i=0 num=0 kind=1 where=factory knobs=2 k0=a,0,1,0,0,0"), None, "a knob missing");
        assert_eq!(parse_fxinfo("fxinfo i=0 num=0 kind=1 where=factory knobs=1 k0=a,0,x,0,0,0"), None, "a knob's number");
    }

    #[test]
    fn numbers_as_the_firmware_makes_them() {
        // osfx_number in C, worked out by hand for "a": FNV-1a 0xE40C292C → 0x800000 | 0x0C292C
        assert_eq!(number("a"), 0x80_0000 | (0xE40C_292C & 0x7F_FFFF));
        for id in ["jane.fuzz-face", "os.chorus", "x"] {
            let n = number(id);
            assert!((NUM_BASE..1 << 24).contains(&n), "{id}: exact in a float and above the factory types");
        }
        assert_ne!(number("os.chorus"), number("os.chorux"));
        assert!(valid_id("jane.fuzz-face") && valid_id("0x") && valid_id("a_b"));
        assert!(!valid_id("") && !valid_id(".a") && !valid_id("Jane") && !valid_id("a b") && !valid_id(&"a".repeat(25)));
    }

    #[test]
    fn a_module_file() {
        let f = fuzz();
        let i = inspect(&f).unwrap();
        assert_eq!(i.blocked, None);
        assert_eq!((i.format, i.abi, i.size as usize), (2, 2, f.len()));
        assert_eq!((i.kind, i.flags, i.cost, i.version), (K_OD, STEREO, 5400, 3));
        assert_eq!((i.name.as_str(), i.id.as_str(), i.author.as_str()), ("Fuzz Face", "jane.fuzz-face", "jane"));
        assert_eq!(i.num, number("jane.fuzz-face"));
        assert_eq!(i.knobs.len(), 3);
        assert_eq!(i.knobs[1], Knob { name: "Tone".into(), lo: 200.0, hi: 5000.0, def: 1200.0, unit: 3, taper: 1, labels: vec![] });
        assert_eq!(i.knobs[2].labels, ["Si", "Ge", "Mix"]);
        // the kinds: os::Kind in the header, the pedal's numbers out
        for (k, want) in [(1, K_MOD), (2, K_DLY), (3, K_REV)] {
            assert_eq!(inspect(&file("a.b", "X", k, 1, 0, &[], 10)).unwrap().kind, want);
        }
    }

    #[test]
    fn files_the_pedal_wont_take() {
        assert!(inspect(b"RIFF....WAVEfmt ").is_err());
        assert!(inspect(&[]).is_err());
        let f = fuzz();
        assert!(inspect(&f[..100]).is_err(), "cut inside the header");
        let mut short = f.clone();
        short.truncate(f.len() - 10);
        assert!(inspect(&short).unwrap().blocked.unwrap().contains("cut short"));
        let mut bad = f.clone();
        *bad.last_mut().unwrap() ^= 1;
        assert!(inspect(&bad).unwrap().blocked.unwrap().contains("checksum"));
        assert!(inspect(&file("Bad Id", "X", 0, 1, 0, &[], 10)).unwrap().blocked.unwrap().contains("id"));
        assert!(inspect(&file("a.other", "X", 4, 1, 0, &[], 10)).unwrap().blocked.unwrap().contains("Other"));
        // format 1 (80-byte header, no id): read, but not installable
        let mut v1 = vec![0u8; HEAD_V1];
        v1[0..4].copy_from_slice(&MAGIC.to_le_bytes());
        v1[4] = 1;
        v1[6] = 1;
        v1[52] = 1;
        v1[56..62].copy_from_slice(b"Chorus");
        v1.extend([0u8; 40]);
        let len = v1.len() as u32;
        v1[8..12].copy_from_slice(&len.to_le_bytes());
        let crc = crc32(&v1);
        v1[12..16].copy_from_slice(&crc.to_le_bytes());
        let i = inspect(&v1).unwrap();
        assert_eq!((i.format, i.name.as_str(), i.kind, i.num), (1, "Chorus", K_MOD, 0));
        assert!(i.blocked.unwrap().contains("old module format"));
    }
}
