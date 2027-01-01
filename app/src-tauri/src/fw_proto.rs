//! Open Stomp custom firmware: the replies of its USB serial protocol, parsed, and what may be
//! sent. Pure functions; the tests feed lines in the exact formats `command()` and the status-line builder
//! in open-stomp-firmware's `firmware/apps/v7-ui/` (`commands.h`, the status line in `main.c`) write.
//!
//! Replies end in `\r\n`. Most start with `ok` or `err`; an unknown command gets `? <command>`. A few have
//! their own form: `settings k=v ...`, ` 0=Midnight,1=...` (themes), `theme <name> bg=RRGGBB ...`
//! (theme_colors), `chain a,b,...` (v58: `chain fixed|free a,b,...`), `params: ...` (help), `flash id ...`, and the numbered lines of
//! `presets` / `slots` before their `ok` line.

use std::collections::BTreeMap;

use serde::Serialize;

/// Slots per kind: 50 before v38, 100 from v38. Taken from the `slots` reply ([`numbered_to`]), never assumed.
/// From build 199 there is no such number: its list has the first 100, then only the ones in use, and its last line says how many
/// are (`ok slots used=`).
/// The most a `slots` reply is believed (drivers/slots.h SLOT_COUNT).
pub const SLOTS_MAX: usize = 4096;
/// Presets (drivers/presets.h PRESET_COUNT).
pub const PRESETS: usize = 100;
/// Scenes per preset (v42, main.c SCENES): `scene 1..4`, status `scene=`.
pub const SCENES: usize = 4;
/// Characters of a preset name (PRESET_NAME 24 with the terminating 0).
pub const PRESET_NAME_MAX: usize = 23;
/// The pedal reads a command into 96 bytes (`usb_read_line(cmd, sizeof cmd)`).
pub const LINE_MAX: usize = 95;
/// Block names `chain` takes, by block id.
pub const CHAIN_NAMES: [&str; 8] = ["gate", "drive", "amp", "cab", "eq", "mod", "delay", "rev"];
/// The extra copies a free chain may hold (v58, main.c chain_name after the eight; os_dsp.h DSP_XKIND order); firmware
/// build 139: the second Amp and Cab (named after the Split).
pub const CHAIN_COPIES: [&str; 11] = ["drive2", "drive3", "eq2", "eq3", "mod2", "mod3", "delay2", "delay3", "rev2", "amp2", "cab2"];
/// The Wah block (v60e, main.c chain_name after the copies): one per free chain, and in a fixed chain too while
/// Settings > Chain > Wah in fixed chains is on (the pedal's `chain` order for a fixed chain still names the eight).
pub const CHAIN_WAH: &str = "wah";
/// The Split (firmware build 83, main.c chain_name after the Wah): one per free chain; the blocks after it with a
/// `row_<block>` of 1 / 2 are its rows A / B, then the Merge. Never in a fixed chain.
pub const CHAIN_SPLIT: &str = "split";
/// Blocks in a free chain at most (v58, DSP_CHAIN).
pub const CHAIN_MAX: usize = 12;
/// What `chain` takes besides an order (v58): `free` / `fixed` convert the preset's chain, `clear` empties a free one.
pub const CHAIN_ACTIONS: [&str; 3] = ["free", "fixed", "clear"];
/// `theme_color` roles, in tc[] order.
pub const THEME_ROLES: [&str; 16] =
    ["bg", "panel", "sel", "accent", "text", "dim", "off", "track", "gate", "od", "amp", "cab", "eq", "mod", "delay", "rev"];
/// What `loop` takes (v45, the looper footswitches' jobs): `a` record / play / overdub, `b` stop / play, `undo`
/// (undo or redo the last overdub), `clear`; build 140: `redo`, half speed and reverse on / off.
pub const LOOP_ACTIONS: [&str; 9] = ["a", "b", "undo", "clear", "redo", "half on", "half off", "rev on", "rev off"];

/// Build 140 `loop wave`: `loopwave <240 peaks, two hex digits each>`.
pub fn parse_loop_wave(line: &str) -> Option<Vec<u8>> {
    let h = line.strip_prefix("loopwave ")?.trim();
    if h.len() % 2 != 0 || h.is_empty() {
        return None;
    }
    (0..h.len()).step_by(2).map(|i| u8::from_str_radix(h.get(i..i + 2)?, 16).ok()).collect()
}
/// What `ui` takes (remote knob and buttons). `fsboth`: both footswitches tapped (v39; the next footswitch mode from
/// v43), `fshold`: both held (v43c; the tuner).
pub const UI_ACTIONS: [&str; 12] = ["cw", "ccw", "press", "back", "hold", "sys", "savebtn", "geqbtn", "fsl", "fsr", "fsboth", "fshold"];

/// A status line (`t=12.3 dsp=41.2 ... nam=SVT_VR ir=none`) as key → text. `None` for other lines.
/// Values stay text: most are numbers with three decimals, some aren't (`ui=Amp:2:edit`, `in=-inf`,
/// `bat=?`, `lcd_dma=on(works)`, `ua_db=-6/mute`, names with `_` for spaces).
pub fn parse_status(line: &str) -> Option<BTreeMap<String, String>> {
    if !line.starts_with("t=") {
        return None;
    }
    Some(line.split_whitespace().filter_map(|kv| kv.split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect())
}

/// Does this line end a command's reply?
pub fn is_reply_end(line: &str) -> bool {
    line.starts_with("ok") || line.starts_with("err") || line.starts_with('?')
}

/// `presets` / `slots` lines (`12 name`, `12 (empty)`) into `count` entries, 1-based numbers.
pub fn parse_numbered(lines: &[String], count: usize) -> Vec<Option<String>> {
    let mut out = vec![None; count];
    for l in lines {
        if let Some((n, name)) = l.split_once(' ')
            && let Ok(n) = n.parse::<usize>()
            && (1..=count).contains(&n)
        {
            out[n - 1] = (name != "(empty)").then(|| name.to_string());
        }
    }
    out
}

/// The highest number in a `slots` / `slots ir` reply: as many entries as the pedal has (50 before v38, 100 from v38).
pub fn numbered_to(lines: &[String]) -> Option<usize> {
    lines
        .iter()
        .filter_map(|l| l.split_once(' ').and_then(|(n, _)| n.parse::<usize>().ok()))
        .filter(|&n| (1..=SLOTS_MAX).contains(&n))
        .max()
}

/// Build 199's `slots` (`used`: what its last line says): the first 100 and the others in use; always longer than 100, which is how
/// the rest of the Manager knows that there can be more (`fw_presets::free_slot`). None: a line is missing.
pub fn parse_slots(lines: &[String], used: usize) -> Option<Vec<Option<String>>> {
    let list = parse_numbered(lines, numbered_to(lines)?.max(crate::fw_presets::SLOT_COUNT + 1));
    (has_all(lines, crate::fw_presets::SLOT_COUNT) && list.iter().flatten().count() == used).then_some(list)
}

/// Does a numbered reply have every entry from 1 to `count`?
pub fn has_all(lines: &[String], count: usize) -> bool {
    let mut seen = vec![false; count];
    for n in lines.iter().filter_map(|l| l.split_once(' ')?.0.parse::<usize>().ok()) {
        if (1..=count).contains(&n) {
            seen[n - 1] = true;
        }
    }
    seen.iter().all(|&s| s)
}

/// The `settings` reply: every setting's value, and the ones changed but not yet written to flash
/// (`k=1.000 (not saved yet)`).
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Settings {
    pub values: BTreeMap<String, f64>,
    pub unsaved: Vec<String>,
}

pub fn parse_settings(line: &str) -> Option<Settings> {
    let rest = line.strip_prefix("settings ")?;
    let mut s = Settings::default();
    let mut last: Option<String> = None;
    for tok in rest.split_whitespace() {
        if let Some((k, v)) = tok.split_once('=') {
            if let Ok(v) = v.parse() {
                s.values.insert(k.to_string(), v);
            }
            last = Some(k.to_string());
        } else if tok == "(not"
            && let Some(k) = last.take()
        {
            s.unsaved.push(k);
        }
    }
    Some(s)
}

/// The `themes` reply: ` 0=Midnight,1=Graphite,...,8=Custom` (no prefix) into names by number.
/// One entry of the pedal's MIDI CC maps (v55, `cc` reply): the global map's or the current preset's.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CcEntry {
    pub preset: bool,
    pub cc: u8,
    /// A parameter / setting key (`cc targets`), or None: the CC does nothing in this preset.
    pub target: Option<String>,
    /// The range, in percent of the target's own.
    pub lo: u8,
    pub hi: u8,
    /// Firmware build 120 (`cc list ch`): the entry's own MIDI channel, 1..16, or 0: the receive channel. None: an
    /// older build (no channel field).
    pub ch: Option<u8>,
}

/// `cc n=2/1 g,20,delay_mix,0,100 p,21,none,0,100` → the entries (build 120's `cc list ch`: a sixth field, the
/// channel).
pub fn parse_cc_list(line: &str) -> Option<Vec<CcEntry>> {
    let rest = line.trim().strip_prefix("cc n=")?;
    let mut words = rest.split_whitespace();
    words.next()?;
    let mut out = Vec::new();
    for w in words {
        let f: Vec<&str> = w.split(',').collect();
        if !(f.len() == 5 || f.len() == 6) || (f[0] != "g" && f[0] != "p") {
            return None;
        }
        out.push(CcEntry {
            preset: f[0] == "p",
            // (v60: 128 / 129 = the expression pedal's A / B; firmware build 124 `cc list ch pd`: 128 .. 175, the
            // pedals' states and footswitches)
            cc: f[1].parse().ok().filter(|c: &u8| *c < 176)?,
            target: (f[2] != "none").then(|| f[2].to_string()),
            lo: f[3].parse().ok()?,
            hi: f[4].parse().ok()?,
            ch: match f.get(5) {
                Some(c) => Some(c.parse().ok().filter(|c: &u8| *c <= 16)?),
                None => None,
            },
        });
    }
    Some(out)
}

/// One Per Preset footswitch's mapping (firmware build 120, `fsmap`): the setting it flips and its two values.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FsMapEntry {
    pub key: String,
    pub first: f64,
    pub second: f64,
}

/// `fsmap l=delay_mix,0.200,0.600 r=-` → the left and right footswitches' mappings (None: not mapped).
pub fn parse_fsmap(line: &str) -> Option<Vec<Option<FsMapEntry>>> {
    let rest = line.trim().strip_prefix("fsmap ")?;
    let mut out = vec![None, None];
    for w in rest.split_whitespace() {
        let (side, v) = w.split_once('=')?;
        let i = match side {
            "l" => 0,
            "r" => 1,
            _ => return None,
        };
        if v == "-" {
            continue;
        }
        let f: Vec<&str> = v.split(',').collect();
        if f.len() != 3 || f[0].is_empty() {
            return None;
        }
        out[i] = Some(FsMapEntry { key: f[0].to_string(), first: f[1].parse().ok()?, second: f[2].parse().ok()? });
    }
    Some(out)
}

/// A `fsmap` sub-command the frontend may send: `set l|r <key> <1st> <2nd>` or `clear l|r`, plain words and numbers.
pub fn fsmap_command_ok(line: &str) -> bool {
    let w: Vec<&str> = line.split(' ').collect();
    let side = w.get(1).is_some_and(|s| *s == "l" || *s == "r");
    let num = |s: &str| s.parse::<f64>().is_ok_and(f64::is_finite);
    side && line.len() < 80
        && match w[0] {
            "set" => w.len() == 5 && w[2].chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && num(w[3]) && num(w[4]),
            "clear" => w.len() == 2,
            _ => false,
        }
}

/// `cc targets drive tone ...` → the names a CC may drive.
pub fn parse_cc_targets(line: &str) -> Option<Vec<String>> {
    let rest = line.trim().strip_prefix("cc targets")?;
    Some(rest.split_whitespace().map(String::from).collect())
}

/// A `btn` sub-command the frontend may send (Job::Btn, v56): `learn <action>|off` or `reset`, plain words only.
pub fn btn_command_ok(line: &str) -> bool {
    let first = line.split(' ').next().unwrap_or("");
    ["learn", "reset"].contains(&first) && line.len() < 40 && line.chars().all(|c| c.is_ascii_alphanumeric() || c == ' ' || c == '_')
}

/// A `cc` sub-command the frontend may send (Job::Cc): set / del / clear / learn, with plain words only.
pub fn cc_command_ok(line: &str) -> bool {
    let first = line.split(' ').next().unwrap_or("");
    ["set", "del", "clear", "learn"].contains(&first)
        && line.len() < 80
        && line.chars().all(|c| c.is_ascii_alphanumeric() || c == ' ' || c == '_' || c == '-')
}

pub fn parse_themes(line: &str) -> Option<Vec<String>> {
    let t = line.trim_start();
    if !t.starts_with("0=") {
        return None;
    }
    let mut out = Vec::new();
    for part in t.split(',') {
        let (n, name) = part.split_once('=')?;
        let n: usize = n.trim().parse().ok()?;
        if n != out.len() {
            return None;
        }
        out.push(name.to_string());
    }
    Some(out)
}

/// The `theme_colors` reply: the theme in use and its 16 colours as `RRGGBB`; a block colour of
/// `default` (the block's own colour) is `None`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ThemeColors {
    pub name: String,
    pub colors: Vec<(String, Option<String>)>,
}

pub fn parse_theme_colors(line: &str) -> Option<ThemeColors> {
    let rest = line.strip_prefix("theme ")?;
    let at = rest.find(" bg=")?;
    let name = rest[..at].to_string();
    let colors = rest[at..]
        .split_whitespace()
        .filter_map(|kv| kv.split_once('='))
        .map(|(k, v)| (k.to_string(), (v != "default").then(|| v.to_string())))
        .collect();
    Some(ThemeColors { name, colors })
}

/// The parameter keys the `help` reply lists (`params: gate gate_thresh ... <v> | chain ...`).
pub fn parse_help(line: &str) -> Option<Vec<String>> {
    let rest = line.strip_prefix("params:")?;
    let keys = rest.split(" <v>").next()?;
    Some(keys.split_whitespace().map(str::to_string).collect())
}

/// A `chain` reply: whether the chain is free (v58; `None` before), and the blocks in order.
#[derive(Clone, Debug, PartialEq)]
pub struct ChainReply {
    pub free: Option<bool>,
    pub order: Vec<String>,
}

/// A name `chain` knows: one of the eight, a copy (v58), the Wah (v60e) or the Split (build 83).
fn chain_block(n: &str) -> bool {
    CHAIN_NAMES.contains(&n) || CHAIN_COPIES.contains(&n) || n == CHAIN_WAH || n == CHAIN_SPLIT
}

/// Each of the eight once, plus (`wah`) the Wah or not: a fixed chain.
fn fixed_chain(order: &[&str], wah: bool) -> bool {
    let eight: Vec<&str> = order.iter().copied().filter(|n| !(wah && *n == CHAIN_WAH)).collect();
    eight.len() == CHAIN_NAMES.len() && CHAIN_NAMES.iter().all(|n| eight.contains(n))
}

/// `chain gate,drive,...` / `ok chain gate,drive,...` (before v58: always the eight), or from v58
/// `chain fixed gate,drive,...` / `ok chain free amp,cab,delay2` / `chain free` (an empty free chain); from v60e a
/// fixed chain may hold the Wah (`chain fixed wah,gate,drive,...`).
pub fn parse_chain(line: &str) -> Option<ChainReply> {
    let rest = line.strip_prefix("ok chain ").or_else(|| line.strip_prefix("chain "))?.trim();
    let (free, list) = match rest.split_once(' ').unwrap_or((rest, "")) {
        ("free", l) => (Some(true), l),
        ("fixed", l) => (Some(false), l),
        _ => (None, rest),
    };
    let order: Vec<String> = list.split(',').map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect();
    let names: Vec<&str> = order.iter().map(String::as_str).collect();
    let mut seen = names.clone();
    seen.sort();
    seen.dedup();
    let ok = seen.len() == order.len()
        && names.iter().all(|n| chain_block(n))
        && match free {
            Some(true) => order.len() <= CHAIN_MAX,
            Some(false) => fixed_chain(&names, true),
            None => fixed_chain(&names, false),
        };
    ok.then_some(ChainReply { free, order })
}

/// An order the frontend may send: a fixed chain has each of the eight once (v60e: and the Wah, when it holds it); a
/// free one (v58) up to 12 different blocks, the copies and the Wah included (each kind's limit is in its names: one
/// gate, three OD/FX, ...).
pub fn chain_order_ok(order: &[String], free: bool) -> Result<(), String> {
    let names: Vec<&str> = order.iter().map(String::as_str).collect();
    let mut seen = names.clone();
    seen.sort();
    seen.dedup();
    if seen.len() != order.len() {
        return Err("A block can be in the chain once.".into());
    }
    if !free {
        return if fixed_chain(&names, true) { Ok(()) } else { Err("The chain needs each of the eight blocks once.".into()) };
    }
    if let Some(n) = names.iter().find(|n| !chain_block(n)) {
        return Err(format!("Not a block: {n}"));
    }
    if order.len() > CHAIN_MAX {
        return Err(format!("The chain holds {CHAIN_MAX} blocks at most."));
    }
    Ok(())
}

/// A parameter or setting key as the firmware names them (`keys[]`, `skeys[]`: PRESET_KEY 16 with the 0).
pub fn valid_key(k: &str) -> bool {
    (1..=15).contains(&k.len()) && k.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// A number the firmware's `parse_float` reads whole: optional minus, digits, optional fraction.
pub fn valid_number(v: &str) -> bool {
    let d = v.strip_prefix('-').unwrap_or(v);
    let (int, frac) = d.split_once('.').unwrap_or((d, ""));
    v.len() <= 16 && !int.is_empty() && int.bytes().all(|b| b.is_ascii_digit()) && frac.bytes().all(|b| b.is_ascii_digit()) && (!d.contains('.') || !frac.is_empty())
}

/// A preset name the pedal stores as given: printable ASCII (others become `?`, as the pedal does),
/// trimmed, at most 23 characters.
pub fn clean_name(name: &str) -> String {
    let s: String = name.trim().chars().map(|c| if (' '..='~').contains(&c) { c } else { '?' }).take(PRESET_NAME_MAX).collect();
    s.trim_end().to_string()
}

/// A command typed into the console: one line of printable ASCII that fits the pedal's buffer. Uploads
/// are refused: the pedal would wait for raw bytes.
pub fn clean_console(line: &str) -> Result<String, String> {
    let l = line.trim();
    if l.is_empty() {
        return Err("Type a command.".into());
    }
    if !l.chars().all(|c| (' '..='~').contains(&c)) {
        return Err("Only printable ASCII can be sent.".into());
    }
    if l.len() > LINE_MAX {
        return Err(format!("The pedal reads at most {LINE_MAX} characters per command."));
    }
    if l.split_whitespace().next() == Some("upload") {
        return Err("Uploads need the file's bytes: use Import or Try a File.".into());
    }
    Ok(l.to_string())
}

/// `#rrggbb` / `RRGGBB` → `RRGGBB` for `theme_color`.
pub fn clean_hex(c: &str) -> Option<String> {
    let h = c.trim().trim_start_matches('#');
    (h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit())).then(|| h.to_ascii_uppercase())
}

#[cfg(test)]
mod tests {

    #[test]
    fn cc_lists() {
        let l = parse_cc_list("cc n=2/1 g,20,delay_mix,0,100 g,21,drive,20,60 p,21,none,0,100").unwrap();
        assert_eq!(l.len(), 3);
        assert_eq!(l[1], CcEntry { preset: false, cc: 21, target: Some("drive".into()), lo: 20, hi: 60, ch: None });
        assert_eq!(l[2].target, None);
        assert!(l[2].preset);
        assert_eq!(parse_cc_list("cc n=0/0"), Some(vec![]));
        let e = parse_cc_list("cc n=1/0 g,129,delay_mix,0,100").unwrap();
        assert_eq!(e[0].cc, 129);
        assert_eq!(parse_cc_list("cc n=1/0 g,175,delay_mix,0,100").unwrap()[0].cc, 175);
        assert_eq!(parse_cc_list("cc n=1/0 g,176,delay_mix,0,100"), None);
        assert_eq!(parse_cc_list("ok cc set"), None);
        let c = parse_cc_list("cc n=1/1 g,21,drive,20,60,5 p,22,none,0,100,0").unwrap();
        assert_eq!((c[0].ch, c[1].ch), (Some(5), Some(0)));
        assert_eq!(parse_cc_list("cc n=1/0 g,21,drive,20,60,17"), None);
        assert_eq!(parse_fsmap("fsmap l=- r=delay,0.000,1.000"),
            Some(vec![None, Some(FsMapEntry { key: "delay".into(), first: 0.0, second: 1.0 })]));
        assert_eq!(parse_fsmap("? fsmap"), None);
        assert!(fsmap_command_ok("set r delay_mix 0.2 0.6") && fsmap_command_ok("clear l"));
        assert!(!fsmap_command_ok("set x delay 0 1") && !fsmap_command_ok("set l delay 0") && !fsmap_command_ok("set l a;b 0 1"));
        assert_eq!(parse_cc_targets("cc targets gate drive").unwrap(), ["gate", "drive"]);
        assert!(cc_command_ok("set g 20 delay_mix 0 100"));
        assert!(!cc_command_ok("set g 20 x\npreset_delete 1"));
        assert!(!cc_command_ok("preset_delete 1"));
        assert!(btn_command_ok("learn tuner") && btn_command_ok("learn off") && btn_command_ok("reset"));
        assert!(!btn_command_ok("learn x\nreboot") && !btn_command_ok("flash 0"));
    }

    use super::*;

    /// A status line as main.c builds it (v35): the selected types' knobs only, then level, input, perf,
    /// USB audio, power and the loaded model and IR.
    pub const STATUS: &str = "t=1234.5 dsp=41.2 max=57.9 late=0 ovl=0 starve=0 err=0 rate=48000 ui=home:preset preset=7 edited=1 \
enc=12/30 knob=200 gate=1.000 gate_thresh=-60.000 drive_on=1.000 drive=0.300 tone=0.700 mix=1.000 amp=1.000 amp_in=0.000 \
amp_out=-3.000 amp_model=2.000 cab=1.000 cab_ir=50.000 cab_level=0.000 eq=0.000 eq_type=1.000 eq6_100=3.000 eq6_220=0.000 \
eq6_500=-2.000 eq6_1k2=0.000 eq6_2k5=0.000 eq6_6k4=0.000 eq6_level=0.000 mod=0.000 mod_type=6.000 rot_speed=1.000 \
rot_depth=0.700 rot_mix=1.000 delay=1.000 delay_ms=375.000 delay_type=2.000 delay_note=1.000 tape_fb=0.500 tape_mix=0.400 \
tape_wow=0.400 tape_age=0.400 rev=0.000 rev_type=0.000 rev_decay=0.500 rev_tone=0.600 rev_mix=0.300 pos_gate=0.000 \
pos_drive=1.000 pos_amp=2.000 pos_cab=3.000 pos_eq=4.000 pos_mod=5.000 pos_delay=6.000 pos_rev=7.000 od_type=0.000 \
level=0.784 in=-23.4 fb=1 fb_mem=3 dly_mem=3 lcd_dma=on(works) lcd_diff=on ui_ms_max=4.1 pass_ms_max=6.0 dma_ms_max=2.2 \
cpu_send_ms_max=0.0 px_dma=1200 px_cpu=0 theme=6 ua_rec=0 ua_play=1 ua_fifo=96 ua_under=0 ua_blocks=0/1234 ua_db=mute/-6 \
bat=64 bat_now=63 bat_mv=3912 bat_adc=241.5 vbus=1 host=1 charging=0 paused=1 gpio2_20=0 charge_usb=0 nam=SVT-VR_Normal ir=none";

    #[test]
    fn status_line_fields() {
        let s = parse_status(STATUS).unwrap();
        assert_eq!(s["t"], "1234.5");
        assert_eq!(s["ui"], "home:preset");
        assert_eq!(s["preset"], "7");
        assert_eq!(s["edited"], "1");
        assert_eq!(s["gate_thresh"], "-60.000");
        assert_eq!(s["eq_type"], "1.000");
        assert!(s.contains_key("eq6_100") && !s.contains_key("eq_bass"), "only the selected EQ type's knobs");
        assert_eq!(s["lcd_dma"], "on(works)");
        assert_eq!(s["ua_db"], "mute/-6");
        assert_eq!(s["ua_blocks"], "0/1234");
        assert_eq!(s["nam"], "SVT-VR_Normal");
        assert_eq!(s["ir"], "none");
        assert_eq!(s["bat"], "64");
        assert_eq!(s["in"], "-23.4");
        assert_eq!(s["pos_rev"], "7.000");
        assert!(parse_status("ok gate").is_none());
    }

    #[test]
    fn status_quirks() {
        // no input, battery not measured yet, the ADC calibration failed, a model that didn't load
        let s = parse_status("t=0.2 dsp=0.0 in=-inf adc=CALFAIL fb=0 fb_mem=0 dly_mem=3 mem=ERR lcd_dma=off(absent) bat=? nam=LOADFAIL").unwrap();
        assert_eq!(s["in"], "-inf");
        assert_eq!(s["bat"], "?");
        assert_eq!(s["adc"], "CALFAIL");
        assert_eq!(s["mem"], "ERR");
        assert_eq!(s["nam"], "LOADFAIL");
    }

    #[test]
    fn numbered_lists() {
        let mut lines: Vec<String> = (1..=50).map(|i| format!("{i} (empty)")).collect();
        lines[0] = "1 SVT-VR Normal".into();
        lines[49] = "50 Last one".into();
        lines.push("ok slots".into());
        let s = parse_numbered(&lines, 50);
        assert_eq!(s.len(), 50);
        assert_eq!(numbered_to(&lines), Some(50), "a v37 pedal");
        assert!(has_all(&lines, 50) && !has_all(&lines[1..], 50));
        let v38: Vec<String> = (1..=100).map(|i| if i == 100 { "100 Hundred".into() } else { format!("{i} (empty)") }).chain(["ok slots".into()]).collect();
        let s38 = parse_numbered(&v38, numbered_to(&v38).unwrap());
        assert_eq!(s38.len(), 100, "a v38 pedal: 100");
        assert_eq!(s38[99].as_deref(), Some("Hundred"));
        assert_eq!(s[0].as_deref(), Some("SVT-VR Normal"));
        assert_eq!(s[1], None);
        assert_eq!(s[49].as_deref(), Some("Last one"));

        let mut p: Vec<String> = (1..=PRESETS).map(|i| format!("{i} (empty)")).collect();
        p[99] = "100 Big Muff Lead".into();
        let p = parse_numbered(&p, PRESETS);
        assert_eq!(p[99].as_deref(), Some("Big Muff Lead"));
        assert_eq!(p.iter().flatten().count(), 1);
    }

    #[test]
    fn settings_reply() {
        let line = "settings charge_usb=0.000 theme=8.000 (not saved yet) name_size=0.000 in_trim=-3.000 geq_hcut=20000.000 \
geq_lmid_q=1.000 play_level=0.950 (not saved yet) tc_bg=790034.000 fb_mem=3.000";
        let s = parse_settings(line).unwrap();
        assert_eq!(s.values["theme"], 8.0);
        assert_eq!(s.values["in_trim"], -3.0);
        assert_eq!(s.values["geq_hcut"], 20000.0);
        assert_eq!(s.values["play_level"], 0.95);
        assert_eq!(s.unsaved, vec!["theme".to_string(), "play_level".to_string()]);
        assert_eq!(s.values.len(), 9);
        assert!(parse_settings("ok settings").is_none());
    }

    #[test]
    fn themes_reply() {
        let t = parse_themes(" 0=Midnight,1=Graphite,2=Ocean,3=Forest,4=Ember,5=Violet,6=Amber Terminal,7=Slate,8=Custom").unwrap();
        assert_eq!(t.len(), 9);
        assert_eq!(t[6], "Amber Terminal");
        assert_eq!(t[8], "Custom");
        assert!(parse_themes("ok theme").is_none());
    }

    #[test]
    fn theme_colors_reply() {
        let line = "theme Amber Terminal bg=000000 panel=181000 sel=383800 accent=FFB200 text=FFC64A dim=AD7D21 off=5A4110 \
track=100C00 gate=FFB200 od=FF9600 amp=FF7900 cab=E6A239 eq=FFCA52 mod=DE8E10 delay=FFD273 rev=EFB639";
        let t = parse_theme_colors(line).unwrap();
        assert_eq!(t.name, "Amber Terminal");
        assert_eq!(t.colors.len(), 16);
        assert_eq!(t.colors[0], ("bg".into(), Some("000000".into())));
        let m = parse_theme_colors("theme Midnight bg=080C10 panel=181C21 sel=293142 accent=FFB231 text=EFEBEF dim=949CAD off=4A5562 track=101418 gate=default od=default amp=default cab=default eq=default mod=default delay=default rev=default").unwrap();
        assert_eq!(m.name, "Midnight");
        assert_eq!(m.colors[8], ("gate".into(), None));
    }

    #[test]
    fn help_reply() {
        let h = parse_help("params: gate gate_thresh drive_on drive tone mix <v> | chain [gate,drive,...] | ui cw|ccw").unwrap();
        assert_eq!(h, ["gate", "gate_thresh", "drive_on", "drive", "tone", "mix"]);
    }

    #[test]
    fn chain_replies() {
        let c = parse_chain("ok chain gate,amp,drive,cab,eq,mod,delay,rev").unwrap();
        assert_eq!(c.order[1], "amp");
        assert_eq!(c.free, None, "before v58");
        assert_eq!(parse_chain("chain gate,drive,amp,cab,eq,mod,delay,rev").unwrap().order[7], "rev");
        assert!(parse_chain("err chain: all 8 of gate drive amp cab eq mod delay rev, once each").is_none());
        // v58
        let f = parse_chain("chain fixed gate,drive,amp,cab,eq,mod,delay,rev").unwrap();
        assert_eq!((f.free, f.order.len()), (Some(false), 8));
        let f = parse_chain("ok chain free amp,cab,delay2,drive,drive3").unwrap();
        assert_eq!(f.free, Some(true));
        assert_eq!(f.order, ["amp", "cab", "delay2", "drive", "drive3"]);
        assert_eq!(parse_chain("chain free").unwrap(), ChainReply { free: Some(true), order: vec![] }, "an empty free chain");
        assert_eq!(parse_chain("chain free gate,drive,drive2,drive3,amp,cab,eq,eq2,eq3,mod,delay,rev").unwrap().order.len(), 12);
        assert!(parse_chain("chain free gate,drive,drive2,drive3,amp,cab,eq,eq2,eq3,mod,delay,rev,rev2").is_none(), "13");
        assert!(parse_chain("chain fixed gate,drive,amp,cab").is_none(), "a fixed chain has the eight");
        assert!(parse_chain("chain fixed gate,drive2,amp,cab,eq,mod,delay,rev").is_none(), "and no copies");
        assert!(parse_chain("chain free amp,amp").is_none());
        assert!(parse_chain("chain free amp,fuzz").is_none());
        assert!(parse_chain("err chain: up to 12 different blocks (gate drive amp cab eq mod delay rev, drive2 drive3 eq2 eq3 mod2 mod3 delay2 delay3 rev2)").is_none());
        // v60e: the Wah, in a free chain and (Wah in fixed chains) a fixed one
        assert_eq!(parse_chain("chain fixed wah,gate,drive,amp,cab,eq,mod,delay,rev").unwrap().order[0], "wah");
        assert_eq!(parse_chain("ok chain fixed gate,drive,amp,wah,cab,eq,mod,delay,rev").unwrap().order.len(), 9);
        assert_eq!(parse_chain("ok chain free wah,amp,cab").unwrap().order[0], "wah");
        assert!(parse_chain("chain wah,gate,drive,amp,cab,eq,mod,delay,rev").is_none(), "before v58: the eight");
        assert!(parse_chain("chain fixed wah,gate,drive,amp,cab,eq,mod,delay").is_none());
        assert!(parse_chain("chain free wah,wah").is_none());
        // build 83: the Split, free chains only
        assert_eq!(parse_chain("ok chain free amp,cab,split,delay,delay2,rev").unwrap().order[2], "split");
        // build 139: the second Amp and Cab
        assert_eq!(parse_chain("ok chain free split,amp,cab,amp2,cab2,rev").unwrap().order[4], "cab2");
        assert!(parse_chain("chain fixed split,gate,drive,amp,cab,eq,mod,delay,rev").is_none());
    }

    #[test]
    fn chain_orders_sent() {
        let v = |s: &str| s.split(',').filter(|x| !x.is_empty()).map(String::from).collect::<Vec<_>>();
        assert!(chain_order_ok(&v("gate,amp,drive,cab,eq,mod,delay,rev"), false).is_ok());
        assert!(chain_order_ok(&v("gate,amp"), false).is_err());
        assert!(chain_order_ok(&v("gate,amp,drive2,cab,eq,mod,delay,rev"), false).is_err());
        assert!(chain_order_ok(&v("amp,delay2,cab"), true).is_ok());
        assert!(chain_order_ok(&v(""), true).is_ok(), "an empty free chain (sent as chain clear)");
        assert!(chain_order_ok(&v("amp,amp"), true).is_err());
        assert!(chain_order_ok(&v("amp,rev3"), true).is_err());
        assert!(chain_order_ok(&v("amp\npreset_delete 1"), true).is_err());
        assert!(chain_order_ok(&v("gate,drive,drive2,drive3,amp,cab,eq,eq2,eq3,mod,delay,rev,rev2"), true).is_err());
        // v60e: the Wah
        assert!(chain_order_ok(&v("gate,wah,amp,drive,cab,eq,mod,delay,rev"), false).is_ok());
        assert!(chain_order_ok(&v("gate,wah,amp,drive,cab,eq,mod,delay"), false).is_err());
        assert!(chain_order_ok(&v("gate,wah,amp,drive2,cab,eq,mod,delay,rev"), false).is_err());
        assert!(chain_order_ok(&v("wah,amp,cab"), true).is_ok());
        assert!(chain_order_ok(&v("wah,amp,wah"), true).is_err());
        assert!(chain_order_ok(&v("wah2,amp"), true).is_err());
        // build 83: the Split
        assert!(chain_order_ok(&v("amp,cab,split,delay,delay2"), true).is_ok());
        assert!(chain_order_ok(&v("split,gate,amp,drive,cab,eq,mod,delay,rev"), false).is_err());
        assert!(chain_order_ok(&v("split,split"), true).is_err());
    }

    #[test]
    fn what_may_be_sent() {
        assert!(valid_key("boostrc_treble") && valid_key("eq10_16k") && valid_key("geq_treble_hz"));
        assert!(!valid_key("drive\npreset_delete") && !valid_key("") && !valid_key("Drive"));
        assert!(valid_number("-60") && valid_number("0.35") && valid_number("20000"));
        assert!(!valid_number("1e3") && !valid_number("0.") && !valid_number(".5") && !valid_number("nan") && !valid_number("1 2"));
        assert_eq!(clean_name("  Big Muff Lead  "), "Big Muff Lead");
        assert_eq!(clean_name("Café"), "Caf?");
        assert_eq!(clean_name(&"x".repeat(40)).len(), 23);
        assert_eq!(clean_hex("#a0b1c2").as_deref(), Some("A0B1C2"));
        assert!(clean_hex("12345").is_none());
        assert!(clean_console("upload 100 5").is_err());
        assert!(clean_console(&"a".repeat(96)).is_err());
        assert_eq!(clean_console("  flash 4096 ").unwrap(), "flash 4096");
        assert!(is_reply_end("ok gate") && is_reply_end("err preset 1..100") && is_reply_end("? frob"));
        assert!(!is_reply_end("12 (empty)"));
    }
}
