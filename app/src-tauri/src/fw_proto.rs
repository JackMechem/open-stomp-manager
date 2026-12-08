//! Open Stomp custom firmware (private): the replies of its USB serial protocol, parsed, and what may be
//! sent. Pure functions; the tests feed lines in the exact formats `command()` and the status-line builder
//! in soran-firmware-mod's `firmware/apps/v7-ui/main.c` write.
//!
//! Replies end in `\r\n`. Most start with `ok` or `err`; an unknown command gets `? <command>`. A few have
//! their own form: `settings k=v ...`, ` 0=Midnight,1=...` (themes), `theme <name> bg=RRGGBB ...`
//! (theme_colors), `chain a,b,...`, `params: ...` (help), `flash id ...`, and the numbered lines of
//! `presets` / `slots` before their `ok` line.

use std::collections::BTreeMap;

use serde::Serialize;

/// NAM and IR slots per kind (drivers/slots.h SLOT_COUNT).
/// Slots per kind: 50 before v38, 100 from v38. Taken from the `slots` reply ([`parse_slots`]), never assumed.
/// The most a `slots` reply is believed (slot numbers go to the pedal as one byte).
pub const SLOTS_MAX: usize = 255;
/// Presets (drivers/presets.h PRESET_COUNT).
pub const PRESETS: usize = 100;
/// Characters of a preset name (PRESET_NAME 24 with the terminating 0).
pub const PRESET_NAME_MAX: usize = 23;
/// The pedal reads a command into 96 bytes (`usb_read_line(cmd, sizeof cmd)`).
pub const LINE_MAX: usize = 95;
/// Block names `chain` takes, by block id.
pub const CHAIN_NAMES: [&str; 8] = ["gate", "drive", "amp", "cab", "eq", "mod", "delay", "rev"];
/// `theme_color` roles, in tc[] order.
pub const THEME_ROLES: [&str; 16] =
    ["bg", "panel", "sel", "accent", "text", "dim", "off", "track", "gate", "od", "amp", "cab", "eq", "mod", "delay", "rev"];
/// What `ui` takes (remote knob and buttons).
pub const UI_ACTIONS: [&str; 10] = ["cw", "ccw", "press", "back", "hold", "sys", "savebtn", "geqbtn", "fsl", "fsr"];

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

/// A `slots` / `slots ir` reply, as many entries as the pedal lists (50 before v38, 100 from v38).
pub fn parse_slots(lines: &[String]) -> Vec<Option<String>> {
    let count = lines
        .iter()
        .filter_map(|l| l.split_once(' ').and_then(|(n, _)| n.parse::<usize>().ok()))
        .filter(|&n| (1..=SLOTS_MAX).contains(&n))
        .max()
        .unwrap_or(0);
    parse_numbered(lines, count)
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

/// `chain gate,drive,...` or `ok chain gate,drive,...` into the block names in order.
pub fn parse_chain(line: &str) -> Option<Vec<String>> {
    let rest = line.strip_prefix("ok chain ").or_else(|| line.strip_prefix("chain "))?;
    let v: Vec<String> = rest.split(',').map(|s| s.trim().to_string()).collect();
    (v.len() == CHAIN_NAMES.len()).then_some(v)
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
        assert_eq!(parse_slots(&lines), s, "a v37 pedal: 50");
        let v38: Vec<String> = (1..=100).map(|i| if i == 100 { "100 Hundred".into() } else { format!("{i} (empty)") }).chain(["ok slots".into()]).collect();
        let s38 = parse_slots(&v38);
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
        assert_eq!(c[1], "amp");
        assert_eq!(parse_chain("chain gate,drive,amp,cab,eq,mod,delay,rev").unwrap()[7], "rev");
        assert!(parse_chain("err chain: all 8 of gate drive amp cab eq mod delay rev, once each").is_none());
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
