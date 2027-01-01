//! Open Stomp pedals in the activity log: what the status lines say, as rows. A field is a row when it changes; the readings that never
//! rest (levels, load, timings, raw battery) are one row a second. The commands, replies and Bluetooth's notes come from
//! [`crate::fw`]'s link. Everything goes to the hub, which keeps the log ([`crate::logbook`]).
//!
//! Besides, "Record to File": every line to and from the pedal as it is, status lines too, with the time.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use chrono::{DateTime, Local};

/// What a row is about: the panel's chips.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Topic {
    Problems,
    Presets,
    Effects,
    Looper,
    Tuner,
    System,
    Power,
    Usb,
    Bluetooth,
    Readings,
    Commands,
}

impl Topic {
    pub const ALL: [Topic; 11] = [Topic::Problems, Topic::Presets, Topic::Effects, Topic::Looper, Topic::Tuner, Topic::System, Topic::Power, Topic::Usb, Topic::Bluetooth, Topic::Readings, Topic::Commands];

    pub fn key(self) -> &'static str {
        match self {
            Topic::Problems => "problems",
            Topic::Presets => "presets",
            Topic::Effects => "effects",
            Topic::Looper => "looper",
            Topic::Tuner => "tuner",
            Topic::System => "system",
            Topic::Power => "power",
            Topic::Usb => "usb",
            Topic::Bluetooth => "bluetooth",
            Topic::Readings => "readings",
            Topic::Commands => "commands",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Topic::Problems => "Problem",
            Topic::Presets => "Preset",
            Topic::Effects => "Sound",
            Topic::Looper => "Looper",
            Topic::Tuner => "Tuner",
            Topic::System => "System",
            Topic::Power => "Power",
            Topic::Usb => "USB",
            Topic::Bluetooth => "Bluetooth",
            Topic::Readings => "Readings",
            Topic::Commands => "Command",
        }
    }

    /// Many, and hidden unless asked for: the first to go when the log is full.
    pub fn bulk(self) -> bool {
        matches!(self, Topic::Readings | Topic::Commands)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub at: DateTime<Local>,
    pub topic: Topic,
    /// From the app to the pedal.
    pub host: bool,
    pub subject: String,
    pub value: String,
    /// The value before, when this is a change.
    pub from: Option<String>,
    /// Changes of one thing that follow each other closely become one row.
    pub merge: bool,
    /// The pedal's own words.
    pub raw: String,
}

impl Entry {
    pub fn new(topic: Topic, subject: impl Into<String>, value: impl Into<String>) -> Entry {
        Entry { at: Local::now(), topic, host: false, subject: subject.into(), value: value.into(), from: None, merge: false, raw: String::new() }
    }

    fn raw(mut self, raw: impl Into<String>) -> Entry {
        self.raw = raw.into();
        self
    }
}

#[cfg(test)]
thread_local! {
    /// What was logged, for the tests (there is no hub).
    pub static SEEN: std::cell::RefCell<Vec<Entry>> = const { std::cell::RefCell::new(Vec::new()) };
}

pub fn push(e: Entry) {
    #[cfg(test)]
    SEEN.with(|s| s.borrow_mut().push(e.clone()));
    crate::hub::pedal(e);
}

// ───────────────────────────── the status line ─────────────────────────────

/// Never at rest: together, once a second.
const READINGS: &[&str] = &[
    "t", "dsp", "max", "bdsp", "rate", "in", "in4", "lv", "lvb", "tun_cents", "tun_hz", "tun_us", "enc", "knob", "bat_now", "bat_mv", "bat_adc", "bat_raw", "bat_mvf",
    "loop_pos_ms", "loop_wave", "midi_rx", "midi_tx", "ble_rx", "ble_tx", "ble_msgs", "ble_dup_in", "ble_ack_late", "ble_resent", "ua_fifo", "ua_blocks", "ui_ms_max", "pass_ms_max", "dma_ms_max",
    "cpu_send_ms_max", "draw_wait_ms_max", "px_dma", "px_cpu", "draw_waits", "ovl_gap", "ovl_cyc", "ovl_after", "late", "exp", "pd",
];
/// Shown in that row in words; the rest is in its raw text.
const SHOWN: &[(&str, &str, &str)] = &[("dsp", "DSP", "%"), ("max", "peak", "%"), ("in", "input", " dB"), ("pass_ms_max", "slowest pass", " ms")];

/// Counted since the pedal started: a row when there are more. (field, one, several)
const COUNTERS: &[(&str, Topic, &str)] = &[
    ("ovl", Topic::Problems, "Dropout"),
    ("err", Topic::Problems, "Audio error"),
    ("starve", Topic::Readings, "Audio starved"),
    ("ua_under", Topic::Problems, "USB playback gap"),
    ("ble_lost", Topic::Problems, "Bluetooth data lost"),
    ("ble_ovr", Topic::Problems, "Bluetooth overrun"),
    ("ble_err", Topic::Bluetooth, "Bluetooth error"),
    ("ble_txdrop", Topic::Bluetooth, "Bluetooth text dropped"),
    ("ble_bad_in", Topic::Bluetooth, "Bluetooth message damaged"),
    ("ovl_starved", Topic::Readings, "Dropout with the main loop starved"),
];

/// A field's row: its topic and name. None: one of the sound's values, by its own key.
fn named(key: &str) -> Option<(Topic, &'static str)> {
    use Topic::*;
    Some(match key {
        "preset" => (Presets, "Preset"),
        "edited" => (Presets, "Unsaved changes"),
        "scene" => (Presets, "Scene"),
        "scene_vals" => (Presets, "Values the scenes change"),
        "pgen" => (Presets, "Preset list changed"),
        "nam" => (Effects, "Amp model"),
        "nam2" => (Effects, "Second amp's model"),
        "ir" => (Effects, "Cab IR"),
        "ir2" => (Effects, "Second cab's IR"),
        "level" => (Effects, "Volume"),
        "nz" => (Effects, "Normalize, dB"),
        "nz_learn" => (Effects, "Learning Normalize"),
        "ir_skip" => (Effects, "Silence skipped in the IR"),
        "loop" => (Looper, "Looper"),
        "loop_len_ms" => (Looper, "Loop length, ms"),
        "loop_undo" => (Looper, "Undo and redo"),
        "loop_levels" => (Looper, "Undo and redo levels"),
        "loop_play" => (Looper, "Reverse and half speed"),
        "drums" => (Looper, "Drums"),
        "bpm" => (Looper, "Tempo"),
        "tuner" => (Tuner, "Tuner"),
        "tun_note" => (Tuner, "Note"),
        "tun_live" => (Tuner, "Hears a note"),
        "tun_idle" => (Tuner, "Idle"),
        "bat" => (Power, "Battery, %"),
        "charging" => (Power, "Charging"),
        "paused" => (Power, "Charging paused"),
        "charge_usb" => (Power, "Charges from a computer"),
        "gpio2_20" => (Power, "Charger pin"),
        "vbus" => (Usb, "USB power"),
        "host" => (Usb, "Computer"),
        "midi" => (Usb, "USB MIDI"),
        "ua_rec" => (Usb, "Recording over USB"),
        "ua_play" => (Usb, "Playing over USB"),
        "ua_db" => (Usb, "USB audio levels"),
        "ble" => (Bluetooth, "Bluetooth"),
        "ble_host" => (Bluetooth, "A Manager over Bluetooth"),
        "ui" => (System, "Screen"),
        "sgen" => (System, "Settings changed"),
        "theme" => (System, "Theme"),
        "fs_mode" => (System, "Footswitch mode"),
        "cc" => (System, "CC assignments"),
        "fsm" => (System, "Footswitch assignments"),
        "cc_learn" => (System, "Learning a CC"),
        "exp_learn" => (System, "Learning a pedal"),
        "btn_learn" => (System, "Learning a button"),
        "model" => (System, "Pedal model"),
        "adc" => (Problems, "Input converter"),
        "mem" => (Problems, "Memory settings"),
        "fb" => (System, "Screen buffer"),
        "fb_mem" => (System, "Screen memory setting"),
        "dly_mem" => (System, "Delay memory setting"),
        "lcd_dma" => (System, "Screen DMA"),
        "lcd_diff" => (System, "Screen updates: changes only"),
        "lcd_whole" => (System, "Screen updates: whole frames"),
        "dcache" => (System, "Data cache"),
        _ => return None,
    })
}

/// A value as shown: whole numbers without their zeros, 0 / 1 of a switch in words.
fn words(key: &str, v: &str) -> String {
    const SWITCHES: &[&str] = &["edited", "tuner", "tun_live", "tun_idle", "charging", "paused", "charge_usb", "vbus", "midi", "ua_rec", "ua_play", "ble_host", "drums", "cc_learn"];
    if SWITCHES.contains(&key) && (v == "0" || v == "1") {
        return if v == "1" { "On" } else { "Off" }.into();
    }
    match key {
        "host" => return if v == "1" { "Connected" } else { "Not connected" }.into(),
        "nam" | "nam2" | "ir" | "ir2" | "ui" => return v.replace('_', " "),
        _ => {}
    }
    match v.split_once('.') {
        Some((n, d)) if !n.is_empty() && d.bytes().all(|b| b.is_ascii_digit()) => {
            let d = d.trim_end_matches('0');
            if d.is_empty() { n.into() } else { format!("{n}.{d}") }
        }
        _ => v.into(),
    }
}

/// More values of the sound than this at once are a preset or scene loading, and one row.
const MANY: usize = 6;

/// Compares each status line with what was said last. (A field that is missing from one stays as it was: a line can come cut off, and a
/// block that left the chain has no fields.)
#[derive(Default)]
pub struct Tracker {
    last: BTreeMap<String, String>,
    readings_at: Option<Instant>,
}

impl Tracker {
    /// A change the pedal said at once (`ev drive=0.500 midi`): the status line after it has the same value, and isn't another.
    pub fn event(&mut self, line: &str) -> Option<Entry> {
        let mut w = line.strip_prefix("ev ")?.split_whitespace();
        let (k, v) = w.next()?.split_once('=')?;
        let by = if w.next() == Some("midi") { " (MIDI)" } else { "" };
        let mut e = self.change(k, v)?;
        e.value += by;
        Some(e.raw(line))
    }

    fn change(&mut self, k: &str, v: &str) -> Option<Entry> {
        let was = self.last.insert(k.to_string(), v.to_string());
        if was.as_deref() == Some(v) {
            return None;
        }
        let (topic, name) = named(k).map_or_else(|| (Topic::Effects, k.to_string()), |(t, n)| (t, n.to_string()));
        let mut e = Entry::new(topic, name, words(k, v)).raw(format!("{k}={v}"));
        if matches!(k, "nam" | "nam2" | "ir" | "ir2") && v == "LOADFAIL" {
            (e.topic, e.value) = (Topic::Problems, "didn't load".into());
        }
        e.from = was.map(|w| words(k, &w));
        e.merge = topic != Topic::Presets && topic != Topic::Problems;
        Some(e)
    }

    pub fn status(&mut self, f: &BTreeMap<String, String>, now: Instant) -> Vec<Entry> {
        let mut out = Vec::new();
        let num = |m: &BTreeMap<String, String>, k: &str| m.get(k).and_then(|v| v.parse::<f64>().ok());
        let first = self.last.is_empty();
        if first {
            // (how it is at the start: one row, not one for each field)
            let all: Vec<String> = f.iter().map(|(k, v)| format!("{k}={v}")).collect();
            out.push(Entry::new(Topic::System, "State on connecting", format!("{} values", f.len())).raw(all.join(" ")));
        } else if let (Some(was), Some(is)) = (num(&self.last, "t"), num(f, "t"))
            && is + 1.0 < was
        {
            out.push(Entry::new(Topic::Problems, "The pedal restarted", format!("it had run for {was:.0} s")));
            // (its counters start at 0 again)
            self.last.retain(|k, _| !COUNTERS.iter().any(|(c, ..)| c == k) && k != "note");
        }
        let mut sound = Vec::new();
        for (k, v) in f {
            if let Some((_, topic, name)) = COUNTERS.iter().find(|(c, ..)| c == k) {
                let (was, is) = (num(&self.last, k).unwrap_or(0.0), num(f, k).unwrap_or(0.0));
                self.last.insert(k.clone(), v.clone());
                if is > was {
                    let more = if !first && is - was > 1.5 { format!("{:.0} more, ", is - was) } else { String::new() };
                    out.push(Entry::new(*topic, *name, format!("{more}{is:.0} since it started")).raw(format!("{k}={v}")));
                }
            } else if k == "note" {
                // what the pedal says on its screen: `note=<how many so far>:<text>`
                let had = self.last.insert(k.clone(), v.clone());
                if !first && had.as_deref() != Some(v) {
                    let text = v.split_once(':').map_or(v.as_str(), |x| x.1).replace('_', " ");
                    out.push(Entry::new(if text.starts_with("DSP") { Topic::Problems } else { Topic::System }, "The pedal says", text).raw(format!("{k}={v}")));
                }
            } else if READINGS.contains(&k.as_str()) {
                self.last.insert(k.clone(), v.clone());
            } else if let Some(mut e) = self.change(k, v) {
                let bad = e.topic == Topic::Problems;
                if first && !bad {
                    continue;
                }
                // (a field that wasn't there before: a block put in the chain)
                if e.from.is_none() && !bad {
                    e.from = Some("–".into());
                }
                if e.topic == Topic::Effects { sound.push(e) } else { out.push(e) }
            }
        }
        if sound.len() > MANY {
            let raw: Vec<&str> = sound.iter().map(|e| e.raw.as_str()).collect();
            out.push(Entry::new(Topic::Effects, format!("{} values changed together", sound.len()), "").raw(raw.join(" ")));
        } else {
            out.extend(sound);
        }
        if self.readings_at.is_none_or(|t| now.duration_since(t) >= Duration::from_secs(1)) {
            self.readings_at = Some(now);
            let text: Vec<String> = SHOWN.iter().filter_map(|(k, name, unit)| f.get(*k).map(|v| format!("{name} {v}{unit}"))).collect();
            let raw: Vec<String> = READINGS.iter().filter_map(|k| f.get(*k).map(|v| format!("{k}={v}"))).collect();
            if !raw.is_empty() {
                out.push(Entry::new(Topic::Readings, text.join(", "), "").raw(raw.join(" ")));
            }
        }
        out
    }
}

// ───────────────────────────── record to file ─────────────────────────────

struct Recording {
    to: BufWriter<File>,
    path: String,
}
static RECORDING: Mutex<Option<Recording>> = Mutex::new(None);

/// Start (a path) or stop (None).
pub fn record(path: Option<&str>, head: &str) -> Result<(), String> {
    let mut r = RECORDING.lock().expect("recording lock");
    if let Some(mut old) = r.take() {
        old.to.flush().map_err(|e| format!("{}: {e}", old.path))?;
    }
    if let Some(path) = path {
        let mut to = BufWriter::new(File::create(path).map_err(|e| format!("{path}: {e}"))?);
        to.write_all(head.as_bytes()).map_err(|e| format!("{path}: {e}"))?;
        *r = Some(Recording { to, path: path.into() });
    }
    Ok(())
}

/// One line as it went over the link. A file that can't be written any more (a full disk) ends the recording, and says so.
pub fn line(sent: bool, text: &str) {
    let mut r = RECORDING.lock().expect("recording lock");
    let Some(rec) = r.as_mut() else { return };
    if let Err(e) = writeln!(rec.to, "{} {} {text}", Local::now().format("%H:%M:%S%.3f"), if sent { ">" } else { "<" }) {
        let path = r.take().map(|r| r.path).unwrap_or_default();
        drop(r);
        push(Entry::new(Topic::Problems, "Recording stopped", format!("{path}: {e}")));
    }
}

pub fn recording() -> bool {
    RECORDING.lock().expect("recording lock").is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(s: &str) -> BTreeMap<String, String> {
        s.split_whitespace().filter_map(|x| x.split_once('=')).map(|(k, v)| (k.into(), v.into())).collect()
    }
    fn said(v: &[Entry]) -> Vec<String> {
        v.iter().filter(|e| e.topic != Topic::Readings).map(|e| format!("{}|{}|{}|{}", e.topic.key(), e.subject, e.from.as_deref().unwrap_or(""), e.value)).collect()
    }

    #[test]
    fn only_what_changed() {
        let (mut t, now) = (Tracker::default(), Instant::now());
        let a = t.status(&f("t=10.0 dsp=41.2 max=50.0 ovl=3 drive=0.300 preset=1 nam=SVT_VR bat=80 adc=CALFAIL note=2:old"), now);
        assert_eq!(said(&a), ["system|State on connecting||10 values", "problems|Input converter||CALFAIL", "problems|Dropout||3 since it started"]);
        // the same again, other readings: nothing; less than a second later not even those
        assert_eq!(t.status(&f("t=10.2 dsp=44.0 max=52.0 ovl=3 drive=0.300 preset=1 nam=SVT_VR bat=80 adc=CALFAIL note=2:old"), now + Duration::from_millis(200)), []);
        // a line that came cut off, then a whole one: nothing changed
        t.status(&f("t=10.4 ovl=3"), now + Duration::from_millis(300));
        let b = t.status(&f("t=11.2 dsp=99.0 max=100.0 ovl=4 drive=0.450 preset=2 nam=LOADFAIL bat=79 adc=CALFAIL note=3:DSP_overload:_switched_off_Reverb"), now + Duration::from_millis(1200));
        assert_eq!(
            said(&b),
            ["power|Battery, %|80|79", "problems|Amp model|SVT VR|didn't load", "problems|The pedal says||DSP overload: switched off Reverb", "problems|Dropout||4 since it started", "presets|Preset|1|2", "effects|drive|0.3|0.45"]
        );
        assert_eq!(b.last().unwrap().subject, "DSP 99.0%, peak 100.0%");
    }

    #[test]
    fn a_preset_is_one_row_and_a_restart_is_said() {
        let (mut t, now) = (Tracker::default(), Instant::now());
        let many = |v: &str| (0..20).map(|i| format!(" k{i}={v}")).collect::<String>();
        t.status(&f(&format!("t=100.0 ovl=9 preset=1{}", many("0.1"))), now);
        let b = t.status(&f(&format!("t=100.2 ovl=9 preset=2{}", many("0.2"))), now);
        assert_eq!(said(&b), ["presets|Preset|1|2", "effects|20 values changed together||"]);
        assert!(b[1].raw.contains("k7=0.2"));
        let c = t.status(&f(&format!("t=1.0 ovl=1 preset=2{}", many("0.2"))), now);
        assert_eq!(said(&c), ["problems|The pedal restarted||it had run for 100 s", "problems|Dropout||1 since it started"]);
    }

    /// What a pedal's own lines (`PEDAL_LINES=<file>`, a status line each 0.2 s) make in the log.
    #[test]
    #[ignore]
    fn a_real_pedals_lines() {
        let text = std::fs::read_to_string(std::env::var("PEDAL_LINES").unwrap()).unwrap();
        let (mut t, mut now) = (Tracker::default(), Instant::now());
        for l in text.lines() {
            let rows = if l.starts_with("ev ") { t.event(l).into_iter().collect() } else {
                let Some(s) = crate::fw_proto::parse_status(l) else { continue };
                now += Duration::from_millis(200);
                t.status(&s, now)
            };
            for e in rows {
                println!("{:9} {} {} {} [{}]", e.topic.title(), e.subject, e.from.as_deref().unwrap_or(""), e.value, e.raw.chars().take(90).collect::<String>());
            }
        }
    }

    #[test]
    fn events_arent_said_twice() {
        let (mut t, now) = (Tracker::default(), Instant::now());
        t.status(&f("t=1.0 drive=0.300"), now);
        let e = t.event("ev drive=0.500 midi").unwrap();
        assert_eq!((e.from.as_deref(), e.value.as_str(), e.merge), (Some("0.3"), "0.5 (MIDI)", true));
        assert_eq!(said(&t.status(&f("t=1.2 drive=0.500"), now)), [] as [String; 0]);
        assert_eq!(t.event("ok drive"), None);
    }
}
