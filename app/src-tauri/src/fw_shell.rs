//! UI shells: the `.osshell` file, checked here before it is sent, and the pedal's `shlist` / `shinfo` / `shget` replies.
//! A shell draws the pedal's screens; anyone can write one, so its texts come from strangers' files: [`text`] keeps them to
//! plain characters and the length their field has.
//!
//! The file (open-stomp-firmware: firmware/sdk/shell/osshell_abi.h, little-endian): a 192-byte header, the settings (48
//! bytes each), the list settings' choices (16 bytes each), zeroes up to a multiple of 32, then code, data and relocations.
//! Its `crc` field is the CRC-32 of the whole file with that field as zero.
//!
//! The commands (analysis/ui-shells.md there), strings percent-encoded as the effect modules' (fw_fx.rs):
//! `shlist` → `shlist n=<count>/<most> max=<largest file> format= abi= sum= cur=<num>` (0: Original, which isn't listed);
//! `shinfo <i>` → `shinfo i= num= factory= off= ver= abi= state=ok|older|newer|model size= screens= models= id= name=
//! author= settings=<n> s0=<name>,<key>,<type>,<lo>,<hi>,<default>,<step>,<unit>,<choices joined by ;>`;
//! `shput <len> <crc32>`, `shdel <num>`, `shrestore <num>`, `shsel <num>`, `shget <num>` → `shget num= <key>=<value> ...`,
//! `shset <num> <key> <value>`. Fields go by their name; unknown and missing ones are fine.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::fw_convert::crc32;
use crate::fw_fx::{ID_LEN, fields, percent_decode, text_at, u16_at, u32_at, valid_id};

pub const MAGIC: u32 = 0x4853_534F; // "OSSH"
/// The file format read here.
pub const FORMAT: u16 = 1;
pub const HEAD: usize = 192;
const SETTING: usize = 48;
const LABEL: usize = 16;
const MAX_SETTINGS: usize = 12;
const MAX_LABELS: usize = 64;
/// The header's name and author fields, a setting's name and unit.
const NAME: usize = 24;
const AUTHOR: usize = 16;
const SET_NAME: usize = 20;
const UNIT: usize = 4;
/// More than any pedal takes: a larger file isn't even read.
pub const FILE_MOST: u64 = 4 << 20;
/// How many `shinfo` are asked for at most, whatever the pedal says.
pub const LIST_MOST: usize = 4096;

/// A text from a shell's file: at most `most` characters, without control characters and those that turn or hide the text
/// around them.
pub fn text(s: &str, most: usize) -> String {
    let odd = |c: char| {
        c.is_control()
            || matches!(c, '\u{ad}' | '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{fff9}'..='\u{fffb}' | '\u{e0000}'..='\u{e007f}')
    };
    s.chars().filter(|&c| !odd(c)).take(most).collect::<String>().trim().to_string()
}

/// A shell's name to show: its id when it has none.
fn name_or_id(name: &str, id: &str) -> String {
    let n = text(name, NAME);
    if n.is_empty() { id.to_string() } else { n }
}

/// A setting a shell has, as the pedal lists it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Setting {
    pub name: String,
    /// Its number in `shget` / `shset`, as the pedal writes it.
    pub key: String,
    /// "list" (a value is a place in `labels`; an empty label isn't a choice), "switch" or "number".
    pub kind: &'static str,
    pub lo: i32,
    pub hi: i32,
    pub def: i32,
    pub step: i32,
    pub unit: String,
    pub labels: Vec<String>,
}

/// One shell on the pedal (`shinfo`).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Shell {
    /// What `shsel`, `shdel`, `shget` and `shset` take.
    pub num: u32,
    /// Comes with the firmware: `shdel` takes it off the pedal's lists, `shrestore` puts it back.
    pub factory: bool,
    /// ... and it was removed.
    pub hidden: bool,
    /// Stopped because it failed, until it is chosen again.
    pub off: bool,
    pub ver: u32,
    pub size: u32,
    /// "ok", "older" / "newer" (made for older / newer firmware) or "model" (not for this pedal). Anything else the pedal
    /// says is passed on.
    pub state: String,
    pub id: String,
    pub name: String,
    pub author: String,
    pub settings: Vec<Setting>,
}

/// The shells on the pedal: `shlist` and each one's `shinfo`, and the chosen one's settings (`shget`).
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Shells {
    /// How many shells the store takes.
    pub most: usize,
    /// The largest file, the file format and ABI the pedal runs, if it says.
    pub max: Option<u32>,
    pub format: Option<u32>,
    pub abi: Option<u32>,
    /// Shared storage: the largest file that fits now (fw_fx.rs Store); None: older firmware.
    pub big: Option<u32>,
    /// The chosen shell's number; 0: Original.
    pub cur: u32,
    pub list: Vec<Shell>,
    /// The chosen shell's values, by key.
    pub values: BTreeMap<String, i32>,
}

/// The `shlist` reply by itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Head {
    pub count: usize,
    pub most: usize,
    pub max: Option<u32>,
    pub format: Option<u32>,
    pub abi: Option<u32>,
    pub sum: Option<String>,
    pub big: Option<u32>,
    pub cur: u32,
}

fn get<'a>(f: &'a [(String, String)], k: &str) -> Option<&'a str> {
    f.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
}

pub fn parse_shlist(line: &str) -> Option<Head> {
    let f = fields(line, "shlist")?;
    let n = |k: &str| get(&f, k).and_then(|v| v.parse().ok());
    let (count, most) = get(&f, "n")?.split_once('/')?;
    Some(Head {
        count: count.parse().ok()?,
        most: most.parse().ok()?,
        max: n("max"),
        format: n("format"),
        abi: n("abi"),
        sum: get(&f, "sum").map(str::to_string),
        big: n("big"),
        cur: n("cur").unwrap_or(0),
    })
}

/// A whole number, also when it is written as "3.000".
fn whole(v: &str) -> Option<i32> {
    v.parse::<f64>().ok().filter(|x| x.is_finite() && x.abs() < 1e9).map(|x| x.round() as i32)
}

pub fn valid_key(k: &str) -> bool {
    !k.is_empty() && k.len() <= 24 && k.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

/// `<name>,<key>,<type>,<lo>,<hi>,<default>,<step>,<unit>,<choices joined by ;>`. None: a kind this Manager doesn't know,
/// or a row that makes no sense; it isn't shown then.
fn parse_setting(v: &str) -> Option<Setting> {
    let p: Vec<&str> = v.split(',').collect();
    let at = |i: usize| p.get(i).copied().unwrap_or("");
    let key = at(1).to_string();
    if !valid_key(&key) {
        return None;
    }
    let (mut lo, mut hi) = (whole(at(3)), whole(at(4)));
    let mut labels = Vec::new();
    let kind = match at(2) {
        "0" => {
            labels = at(8).split(';').take(MAX_LABELS).map(|l| text(&percent_decode(l), LABEL)).collect();
            if labels.iter().all(|l| l.is_empty()) {
                return None;
            }
            (lo, hi) = (Some(0), Some(labels.len() as i32 - 1));
            "list"
        }
        "1" => {
            (lo, hi) = (Some(0), Some(1));
            "switch"
        }
        "2" => "number",
        _ => return None,
    };
    let (lo, hi) = (lo?, hi?);
    if hi < lo || (kind == "number" && hi == lo) {
        return None;
    }
    let name = text(&percent_decode(at(0)), SET_NAME);
    Some(Setting {
        name: if name.is_empty() { format!("Setting {key}") } else { name },
        key,
        kind,
        lo,
        hi,
        def: whole(at(5)).unwrap_or(lo).clamp(lo, hi),
        step: whole(at(6)).unwrap_or(1).max(1),
        unit: text(&percent_decode(at(7)), UNIT),
        labels,
    })
}

/// A `shinfo` reply. None for anything else, or a line without a number.
pub fn parse_shinfo(line: &str) -> Option<Shell> {
    let f = fields(line, "shinfo")?;
    let n = |k: &str| get(&f, k).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
    let num = get(&f, "num")?.parse::<u32>().ok().filter(|&n| n != 0)?;
    let id = get(&f, "id").map(|v| text(&percent_decode(v), ID_LEN)).unwrap_or_default();
    let nset = (n("settings") as usize).min(MAX_SETTINGS);
    Some(Shell {
        num,
        factory: n("factory") == 1,
        hidden: n("hidden") == 1,
        off: n("off") == 1,
        ver: n("ver"),
        size: n("size"),
        state: text(get(&f, "state").unwrap_or("ok"), 16),
        name: match name_or_id(&get(&f, "name").map(percent_decode).unwrap_or_default(), &id) {
            n if n.is_empty() => format!("Shell {num}"),
            n => n,
        },
        author: get(&f, "author").map(|v| text(&percent_decode(v), AUTHOR)).unwrap_or_default(),
        id,
        settings: (0..nset).filter_map(|i| parse_setting(get(&f, &format!("s{i}"))?)).collect(),
    })
}

/// `shget num=<num> <key>=<value> ...`: the shell's number and its values.
pub fn parse_shget(line: &str) -> Option<(u32, BTreeMap<String, i32>)> {
    let f = fields(line, "shget")?;
    let num = get(&f, "num")?.parse().ok()?;
    Some((num, f.iter().filter(|(k, _)| k != "num").filter_map(|(k, v)| Some((k.clone(), whole(v)?))).collect()))
}

/// The value the pedal took: `ok shset num=<num> <key>=<value>`.
pub fn parse_shset(line: &str, key: &str) -> Option<i32> {
    let f = fields(line, "ok shset")?;
    whole(get(&f, key)?)
}

/// What a pedal's complaint (after `err <command>`) means.
pub fn why(e: &str) -> String {
    let e = e.trim();
    match e {
        "crc" => "it arrived damaged. Check the USB cable and try again",
        "not a shell" => "it isn't a shell",
        "made for older firmware" => "it was made for older firmware. It needs a newer version from its author",
        "made for newer firmware" => "it was made for newer firmware. Update the pedal's firmware",
        "length" | "damaged" => "the file is damaged",
        "size" | "too big" | "code too big" => "it's too big for the pedal",
        "needs too much memory" => "it needs more memory than the pedal has for a shell",
        "bad id" => "its ID isn't valid",
        "id clash" => "its ID can't be told apart from another shell's on the pedal",
        "not made for this pedal" => "it wasn't made for this pedal",
        "full" => "there is no room left. Remove a shell first",
        "flash" => "the pedal couldn't write its memory. Try again",
        "no such shell" => "it isn't on the pedal any more",
        "no such setting" => "the shell has no such setting",
        "range" => "the value is out of range",
        "factory" => "it comes with the firmware",
        "failed" => "it didn't start",
        _ => return text(e, 120),
    }
    .to_string()
}

/// What the connected pedal runs, for [`inspect`]; None: it doesn't say.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Target {
    pub format: Option<u32>,
    pub abi: Option<u32>,
    pub max: Option<u32>,
    /// 1 Dual Stomp, 2 Dual Stomp Lite, 3 Tiny Stomp.
    pub model: Option<u32>,
}

/// What a .osshell file is, and whether the pedal can take it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FileInfo {
    pub size: u32,
    pub name: String,
    pub id: String,
    pub author: String,
    pub version: u16,
    /// The pedals it was made for (model numbers).
    pub models: Vec<u32>,
    /// Its settings' names.
    pub settings: Vec<String>,
    /// Why it can't be installed (None: it can).
    pub blocked: Option<String>,
}

fn i16_at(b: &[u8], o: usize) -> i32 {
    u16_at(b, o) as i16 as i32
}

/// Do the file's parts, settings and choices add up (the firmware's shell_file_check)? Its settings' names, or None.
fn parts(b: &[u8]) -> Option<Vec<String>> {
    let (nset, nlab) = (b[58] as usize, b[59] as usize);
    let n = |o: usize| u32_at(b, o) as u64;
    let (code, data, bss, entry, nreloc, stack, arena) = (n(16), n(20), n(24), n(28), n(32), n(36), n(40));
    let code_at = ((HEAD + SETTING * nset + LABEL * nlab + 31) & !31) as u64;
    if nset > MAX_SETTINGS
        || nlab > MAX_LABELS
        || [code, data, bss, arena, stack].iter().any(|&x| x > 1 << 24)
        || nreloc > 1 << 20
        || (code | data | stack) & 7 != 0
        || stack < 512
        || entry & 1 == 0
        || entry >= code
        || code_at + code + data + 4 * nreloc != b.len() as u64
    {
        return None;
    }
    let mut names = Vec::new();
    let mut labels = 0;
    for i in 0..nset {
        let o = HEAD + SETTING * i;
        let (kind, own) = (b[o + 20], b[o + 21] as i32);
        let (lo, hi, def, step) = (i16_at(b, o + 24), i16_at(b, o + 26), i16_at(b, o + 28), i16_at(b, o + 30));
        let fits = match kind {
            0 => own > 0 && lo == 0 && hi == own - 1,
            1 => own == 0 && lo == 0 && hi == 1,
            2 => own == 0 && step >= 1,
            _ => false,
        };
        if b[o] == 0 || !fits || def < lo || def > hi {
            return None;
        }
        labels += own as usize;
        names.push(text(&text_at(b, o, SET_NAME), SET_NAME));
    }
    (labels == nlab).then_some(names)
}

/// Read a .osshell file and check it for the pedal connected. Err: not a shell at all; Ok with `blocked`: one the pedal
/// won't take. What only the firmware knows (the memory a shell may have) is left to its answer.
pub fn inspect(b: &[u8], pedal: Target) -> Result<FileInfo, String> {
    if b.len() < 8 || u32_at(b, 0) != MAGIC {
        return Err("not an Open Stomp shell (.osshell)".into());
    }
    if b.len() < HEAD {
        return Err("the file is cut short".into());
    }
    let (format, abi) = (u16_at(b, 4), u16_at(b, 6));
    let size = u32_at(b, 8);
    let models: Vec<u32> = (1..32).filter(|m| u32_at(b, 48) >> m & 1 == 1).collect();
    let id = text_at(b, 60, ID_LEN);
    let mut zeroed = b.to_vec();
    zeroed[12..16].fill(0);
    let mut settings = Vec::new();
    // (its format and ABI together say which firmware it is for, as shell_file_check has it)
    let made = (format as u32, abi as u32);
    let runs = (pedal.format.unwrap_or(FORMAT as u32), pedal.abi.unwrap_or(made.1));
    let blocked = if size as usize != b.len() {
        Some(format!("the file is {} bytes, but its header says {size}. It's damaged or cut short", b.len()))
    } else if crc32(&zeroed) != u32_at(b, 12) {
        Some("the file is damaged (its checksum doesn't match)".to_string())
    } else if made > runs {
        Some(why("made for newer firmware"))
    } else if made < runs {
        Some(why("made for older firmware"))
    } else if format != FORMAT {
        Some("this Manager doesn't know its format. Update the Manager".to_string())
    } else {
        match parts(b) {
            None => Some("its parts don't add up. It's damaged, or was built wrong".to_string()),
            Some(s) => {
                settings = s;
                if !valid_id(&id) {
                    Some("its ID isn't valid (lower-case letters and digits, then also . _ -, at most 24)".to_string())
                } else if pedal.model.is_some_and(|m| !models.contains(&m)) {
                    Some(why("not made for this pedal"))
                } else if pedal.max.is_some_and(|m| size > m) {
                    Some(format!("it's {} KB, and the pedal takes at most {} KB", size.div_ceil(1024), pedal.max.unwrap() / 1024))
                } else {
                    None
                }
            }
        }
    };
    let id = text(&id, ID_LEN);
    Ok(FileInfo {
        size,
        name: name_or_id(&text_at(b, 84, NAME), &id),
        author: text(&text_at(b, 108, AUTHOR), AUTHOR),
        version: u16_at(b, 56),
        models,
        settings,
        id,
        blocked,
    })
}

/// A file's bytes, unless it is far too large to be a shell.
pub fn read(path: &str) -> Result<Vec<u8>, String> {
    let e = |e: std::io::Error| format!("Couldn't read {path}: {e}");
    if std::fs::metadata(path).map_err(e)?.len() > FILE_MOST {
        return Err("The file is too large to be a shell.".into());
    }
    std::fs::read(path).map_err(e)
}

/// The shells this Manager comes with (../shells/README.md), for the Shells page's Library.
const INCLUDED: [&[u8]; 2] = [include_bytes!("../shells/stage.osshell"), include_bytes!("../shells/dashboard.osshell")];

/// What they are, and whether the connected pedal takes them.
pub fn included(pedal: Target) -> Vec<FileInfo> {
    INCLUDED.iter().filter_map(|b| inspect(b, pedal).ok()).collect()
}

/// The one with this id.
pub fn included_file(id: &str) -> Option<&'static [u8]> {
    INCLUDED.into_iter().find(|b| inspect(b, Target::default()).is_ok_and(|i| i.id == id))
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// The project's own example shells, as its tool builds them.
    pub const STAGE: &[u8] = INCLUDED[0];
    pub const DASHBOARD: &[u8] = INCLUDED[1];

    #[test]
    fn included_shells() {
        let l = included(LITE);
        let ids: Vec<_> = l.iter().map(|i| (i.id.as_str(), i.blocked.is_none())).collect();
        assert_eq!(ids, [("open-stomp.stage", true), ("open-stomp.dashboard", true)]);
        assert_eq!(included_file("open-stomp.dashboard"), Some(DASHBOARD));
        assert_eq!(included_file("open-stomp.other"), None);
        assert!(included(Target { abi: Some(9), ..LITE }).iter().all(|i| i.blocked.is_some()), "another firmware's");
    }
    /// A Lite with the firmware the examples were made for.
    pub const LITE: Target = Target { format: Some(1), abi: Some(0), max: Some(131_008), model: Some(2) };

    /// A file changed, its checksum made right again.
    pub fn changed(b: &[u8], f: impl FnOnce(&mut Vec<u8>)) -> Vec<u8> {
        let mut b = b.to_vec();
        f(&mut b);
        b[12..16].fill(0);
        let crc = crc32(&b);
        b[12..16].copy_from_slice(&crc.to_le_bytes());
        b
    }

    fn blocked(b: &[u8], t: Target) -> String {
        inspect(b, t).unwrap().blocked.unwrap_or_default()
    }

    #[test]
    fn texts_from_strangers() {
        assert_eq!(text("Big Stage", 24), "Big Stage");
        assert_eq!(text("<b>Hi</b>", 24), "<b>Hi</b>", "only text: the page never takes it as HTML");
        assert_eq!(text("a\nb\u{1b}[31m\u{202e}c\u{200b}", 24), "ab[31mc");
        assert_eq!(text(&"é".repeat(40), 24).chars().count(), 24);
        assert_eq!(text(" \u{7}\t ", 24), "");
    }

    #[test]
    fn shlist_reply() {
        let h = parse_shlist("shlist n=2/22 max=131008 format=1 abi=0 sum=9f3a cur=8754321").unwrap();
        assert_eq!((h.count, h.most, h.max, h.format, h.abi, h.sum.as_deref(), h.cur), (2, 22, Some(131_008), Some(1), Some(0), Some("9f3a"), 8_754_321));
        // another order, a field more, most of them missing
        let h = parse_shlist("shlist cur=0 extra=x n=0/22").unwrap();
        assert_eq!((h.count, h.max, h.sum, h.cur), (0, None, None, 0));
        assert_eq!(parse_shlist("? shlist"), None);
        assert_eq!(parse_shlist("shlist max=3"), None);
    }

    #[test]
    fn shinfo_reply() {
        let s = parse_shinfo(
            "shinfo i=1 num=8754321 factory=0 off=1 ver=3 abi=0 state=ok size=35312 screens=1734 models=14 id=open-stomp.stage \
             name=Big%20Stage author=Open%20Stomp settings=4 s0=Colours,1,0,0,2,1,1,,Pedal;Black%3B%20dark;Paper \
             s1=Preset%20Number,3,1,0,1,1,1,, s2=Corners,4,2,0,10,5,2,px, s3=Dial,9,7,0,1,0,1,,",
        )
        .unwrap();
        assert_eq!((s.num, s.factory, s.off, s.ver, s.size, s.state.as_str()), (8_754_321, false, true, 3, 35312, "ok"));
        assert_eq!((s.id.as_str(), s.name.as_str(), s.author.as_str()), ("open-stomp.stage", "Big Stage", "Open Stomp"));
        assert_eq!(s.settings.len(), 3, "a kind not known here is left out");
        assert_eq!(s.settings[0].labels, ["Pedal", "Black; dark", "Paper"]);
        assert_eq!((s.settings[0].kind, s.settings[0].lo, s.settings[0].hi, s.settings[0].def), ("list", 0, 2, 1));
        assert_eq!((s.settings[1].kind, s.settings[1].key.as_str()), ("switch", "3"));
        let n = &s.settings[2];
        assert_eq!((n.kind, n.lo, n.hi, n.def, n.step, n.unit.as_str()), ("number", 0, 10, 5, 2, "px"));

        // by name, whatever the order; fields missing
        let s = parse_shinfo("shinfo state=newer id=a.b num=9 new=1").unwrap();
        assert_eq!((s.num, s.state.as_str(), s.name.as_str(), s.settings.len(), s.factory), (9, "newer", "a.b", 0, false));
        // a list with a value that isn't a choice (the New Interface's Style has no 2)
        let s = parse_shinfo("shinfo num=9 settings=1 s0=Style,1,0,0,3,0,1,,Aeon;Lofi;;Brutal").unwrap();
        assert_eq!((s.settings[0].labels.len(), s.settings[0].labels[2].as_str(), s.name.as_str()), (4, "", "Shell 9"));
        // no end of text, numbers and rows
        let long = "x".repeat(300);
        let s = parse_shinfo(&format!("shinfo num=9 id=a.b name={long} author={long} settings=99999 s0={long},1,1,,,,,, s1=N,2,2,5,1,0,0,,")).unwrap();
        assert_eq!((s.name.len(), s.author.len(), s.settings.len(), s.settings[0].name.len()), (24, 16, 1, 20));

        for bad in ["err shinfo 0..3", "? shinfo 3", "shinfo i=0 name=x", "shinfo num=0", "shlist n=1/2"] {
            assert_eq!(parse_shinfo(bad), None, "{bad}");
        }
    }

    #[test]
    fn values() {
        let (num, v) = parse_shget("shget num=77 1=2 4=-5 9=1.000 x=what").unwrap();
        assert_eq!((num, v), (77, BTreeMap::from([("1".into(), 2), ("4".into(), -5), ("9".into(), 1)])));
        assert_eq!(parse_shget("shget num=77").unwrap().1.len(), 0);
        assert_eq!(parse_shget("err shget no such shell"), None);
        assert_eq!(parse_shset("ok shset num=77 4=7", "4"), Some(7));
        assert_eq!(parse_shset("ok shset num=77", "4"), None);
    }

    #[test]
    fn the_example_files() {
        let i = inspect(STAGE, LITE).unwrap();
        assert_eq!(i.blocked, None);
        assert_eq!((i.name.as_str(), i.id.as_str(), i.author.as_str(), i.version), ("Big Stage", "open-stomp.stage", "Open Stomp", 2));
        assert_eq!((i.size as usize, i.models.as_slice()), (STAGE.len(), &[1, 2, 3][..]));
        assert_eq!(i.settings, ["Colours", "Chain Strip", "Preset Number", "Bright Footswitches"]);
        let i = inspect(DASHBOARD, LITE).unwrap();
        assert_eq!((i.blocked, i.name.as_str()), (None, "Dashboard"));
        assert_eq!(i.settings, ["Colours", "Block Levels", "Tempo", "Corners"]);
        // a pedal that says nothing about itself
        assert_eq!(inspect(DASHBOARD, Target::default()).unwrap().blocked, None);
    }

    #[test]
    fn files_the_pedal_wont_take() {
        assert!(inspect(b"", LITE).is_err());
        assert!(inspect(b"RIFF....WAVEfmt ", LITE).is_err());
        assert!(inspect(&STAGE[..100], LITE).unwrap_err().contains("cut short"));
        assert!(blocked(&STAGE[..STAGE.len() - 10], LITE).contains("cut short"));
        let mut bit = STAGE.to_vec();
        *bit.last_mut().unwrap() ^= 1;
        assert!(blocked(&bit, LITE).contains("checksum"));

        // for another firmware or pedal
        assert!(blocked(STAGE, Target { abi: Some(1), ..LITE }).contains("older firmware"));
        assert!(blocked(&changed(STAGE, |b| b[6] = 1), LITE).contains("newer firmware"));
        assert!(blocked(&changed(STAGE, |b| b[4] = 2), LITE).contains("newer firmware"));
        assert!(blocked(&changed(STAGE, |b| b[4] = 2), Target { format: Some(2), ..LITE }).contains("Update the Manager"));
        assert!(blocked(&changed(STAGE, |b| b[48] = 1 << 3), LITE).contains("this pedal"));
        assert!(blocked(STAGE, Target { max: Some(20_000), ..LITE }).contains("at most 19 KB"));

        // parts that don't add up, though the checksum is right
        for (what, f) in [
            ("code size", (|b: &mut Vec<u8>| b[16] ^= 8) as fn(&mut Vec<u8>)),
            ("too many settings", |b| b[58] = 200),
            ("too many choices", |b| b[59] = 255),
            ("a choice fewer", |b| b[59] -= 1),
            ("an even entry", |b| b[28] ^= 1),
            ("no stack", |b| b[36..40].fill(0)),
            ("a setting without a name", |b| b[HEAD] = 0),
            ("an unknown kind", |b| b[HEAD + 20] = 9),
            ("a default out of range", |b| b[HEAD + 28] = 100),
        ] {
            assert!(blocked(&changed(STAGE, f), LITE).contains("add up"), "{what}");
        }
        assert!(blocked(&changed(STAGE, |b| b[60] = b'O'), LITE).contains("ID"));
        // any header at all: an answer, never a crash
        for i in 4..HEAD {
            for v in [0, 0x7F, 0xFF] {
                let _ = inspect(&changed(STAGE, |b| b[i] = v), LITE);
            }
        }
    }

    #[test]
    fn what_the_pedal_says() {
        assert!(why("full").contains("Remove a shell"));
        assert!(why(" crc ").contains("damaged"));
        assert_eq!(why("something new"), "something new");
    }
}
