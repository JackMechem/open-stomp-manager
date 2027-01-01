//! The activity log: stores rows, merges knob sweeps into one row, and filters.

use std::time::Duration;

use chrono::{DateTime, Local};
use open_stomp::{Category, Event, Origin};

use crate::fw_log::{Entry, Topic};

const MAX_ROWS: usize = 50_000;
/// Consecutive updates to the same control within this window merge into one row.
const COALESCE_WINDOW: Duration = Duration::from_millis(2500);
/// How far back to look for a row to merge into (skipping hidden plumbing rows).
const COALESCE_LOOKBACK: usize = 12;
/// The same for Open Stomp's rows, where readings and commands come between.
const MERGE_BACK: usize = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowKind {
    Event,
    Mark,
    Info,
    Error,
}

#[derive(Clone, Debug)]
pub struct Row {
    pub kind: RowKind,
    pub at: DateTime<Local>,
    pub last_at: DateTime<Local>,
    pub origin: Origin,
    pub category: Category,
    pub subject: String,
    pub value: String,
    /// Value before a merged sweep started.
    pub from: Option<String>,
    pub count: u32,
    pub coalesce: Option<u64>,
    pub redundant: bool,
    /// A pedal on Open Stomp: what it is about (`category` isn't used then), and its own words.
    pub topic: Option<Topic>,
    pub text: String,
    pub raw: Vec<u8>,
    /// Monotonic id, for flash animations.
    pub id: u64,
}

impl Row {
    pub fn is_plumbing(&self) -> bool {
        self.redundant || self.category == Category::Protocol
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Filter {
    /// Open Stomp's rows: these topics.
    pub topics: Vec<Topic>,
    pub presets: bool,
    pub effects: bool,
    pub looper: bool,
    pub drum: bool,
    pub tuner: bool,
    pub device: bool,
    pub sysex: bool,
    pub verbose: bool,
    pub pedal: bool,
    pub host: bool,
    pub search: String,
}

impl Default for Filter {
    fn default() -> Self {
        Filter {
            topics: Topic::ALL.into_iter().filter(|t| !t.bulk()).collect(),
            presets: true,
            effects: true,
            looper: true,
            drum: true,
            tuner: true,
            device: true,
            sysex: false,
            verbose: false,
            pedal: true,
            host: true,
            search: String::new(),
        }
    }
}

impl Filter {
    pub fn accepts(&self, r: &Row) -> bool {
        if r.kind != RowKind::Event {
            return self.search_matches(r);
        }
        if let Some(t) = r.topic {
            return self.topics.contains(&t) && self.search_matches(r);
        }
        let origin_ok = match r.origin {
            Origin::Pedal => self.pedal,
            Origin::Host => self.host,
        };
        let cat_ok = match r.category {
            Category::Preset | Category::Volume => self.presets,
            Category::Effect(_) => self.effects,
            Category::Looper => self.looper,
            Category::Drum => self.drum,
            Category::Tuner => self.tuner,
            Category::Settings | Category::Device | Category::Navigation | Category::Unknown => self.device,
            Category::Protocol => self.sysex,
        };
        origin_ok && cat_ok && (self.verbose || !r.redundant) && self.search_matches(r)
    }

    fn search_matches(&self, r: &Row) -> bool {
        let q = self.search.trim();
        if q.is_empty() {
            return true;
        }
        let q = q.to_lowercase();
        r.subject.to_lowercase().contains(&q)
            || r.value.to_lowercase().contains(&q)
            || r.topic.map_or(r.category.label(), Topic::title).to_lowercase().contains(&q)
            || r.text.to_lowercase().contains(&q)
    }
}

#[derive(Default)]
pub struct LogBook {
    pub rows: Vec<Row>,
    next_id: u64,
    /// Bumped whenever rows change, so the view can cache its filtered index.
    pub generation: u64,
}

impl LogBook {
    pub fn clear(&mut self) {
        self.rows.clear();
        self.generation += 1;
    }

    pub fn push_event(&mut self, at: DateTime<Local>, ev: Event) {
        self.generation += 1;
        if let Some(key) = ev.coalesce
            && !ev.redundant
            && let Some(i) = self.merge_target(key, at)
        {
            let id = self.next_id;
            self.next_id += 1;
            let row = &mut self.rows[i];
            if row.from.is_none() {
                row.from = Some(std::mem::take(&mut row.value));
            }
            row.value = ev.value;
            row.subject = ev.subject;
            row.raw = ev.raw;
            row.count += 1;
            row.last_at = at;
            row.id = id;
            return;
        }
        let row = Row {
            kind: RowKind::Event,
            at,
            last_at: at,
            origin: ev.origin,
            category: ev.category,
            subject: ev.subject,
            value: ev.value,
            from: None,
            count: 1,
            coalesce: ev.coalesce,
            redundant: ev.redundant,
            topic: None,
            text: String::new(),
            raw: ev.raw,
            id: 0,
        };
        self.push(row);
    }

    /// A row of a pedal on Open Stomp.
    pub fn push_entry(&mut self, e: Entry) {
        self.generation += 1;
        let n = self.rows.len();
        // (the same thing again a moment later: one row, over whatever came between)
        let same = |r: &Row| r.topic == Some(e.topic) && r.coalesce.is_some() && r.subject == e.subject && (e.at - r.last_at).to_std().is_ok_and(|d| d < COALESCE_WINDOW);
        if e.merge && let Some(i) = (n.saturating_sub(MERGE_BACK)..n).rev().find(|&i| same(&self.rows[i])) {
            let id = self.next_id;
            self.next_id += 1;
            let row = &mut self.rows[i];
            (row.value, row.text, row.last_at, row.id) = (e.value, e.raw, e.at, id);
            row.count += 1;
            return;
        }
        self.push(Row {
            kind: RowKind::Event,
            at: e.at,
            last_at: e.at,
            origin: if e.host { Origin::Host } else { Origin::Pedal },
            category: Category::Device,
            subject: e.subject,
            value: e.value,
            from: e.from,
            count: 1,
            coalesce: e.merge.then_some(0),
            redundant: false,
            topic: Some(e.topic),
            text: e.raw,
            raw: vec![],
            id: 0,
        });
    }

    pub fn push_note(&mut self, at: DateTime<Local>, kind: RowKind, text: String) {
        self.generation += 1;
        self.push(Row {
            kind,
            at,
            last_at: at,
            origin: Origin::Host,
            category: Category::Device,
            subject: text,
            value: String::new(),
            from: None,
            count: 1,
            coalesce: None,
            redundant: false,
            topic: None,
            text: String::new(),
            raw: vec![],
            id: 0,
        });
    }

    fn push(&mut self, mut row: Row) {
        row.id = self.next_id;
        self.next_id += 1;
        self.rows.push(row);
        if self.rows.len() > MAX_ROWS {
            // (the readings and commands first: an evening of them mustn't push out the one dropout)
            let bulk = |r: &Row| r.topic.is_some_and(Topic::bulk);
            let mut go = MAX_ROWS / 10;
            if self.rows.iter().filter(|r| bulk(r)).count() >= go {
                self.rows.retain(|r| {
                    let out = go > 0 && bulk(r);
                    go -= usize::from(out);
                    !out
                });
            } else {
                self.rows.drain(..go);
            }
        }
    }

    fn merge_target(&self, key: u64, at: DateTime<Local>) -> Option<usize> {
        let n = self.rows.len();
        let mut found = None;
        for i in (n.saturating_sub(COALESCE_LOOKBACK)..n).rev() {
            let r = &self.rows[i];
            if r.coalesce == Some(key) && !r.redundant {
                let recent = (at - r.last_at).to_std().map(|d| d < COALESCE_WINDOW).unwrap_or(true);
                if recent {
                    found = Some(i);
                }
                break;
            }
            if !r.is_plumbing() {
                break;
            }
        }
        found
    }

    pub fn export_text(&self, filter: &Filter) -> String {
        let mut s = String::new();
        for r in self.rows.iter().filter(|r| filter.accepts(r)) {
            let t = r.at.format("%H:%M:%S%.3f");
            match r.kind {
                RowKind::Mark => s.push_str(&format!("{t}  ===== {} =====\n", r.subject)),
                RowKind::Info | RowKind::Error => s.push_str(&format!("{t}  -- {}\n", r.subject)),
                RowKind::Event => {
                    let who = if r.origin == Origin::Pedal { "PEDAL" } else { "HOST " };
                    if let Some(topic) = r.topic {
                        let from = r.from.as_ref().map_or(String::new(), |f| format!("{f} → "));
                        let times = if r.count > 1 { format!(" (×{})", r.count) } else { String::new() };
                        // (its own words, where they say more)
                        let raw = if r.text.is_empty() || r.text.contains('\n') { String::new() } else { format!("   [{}]", r.text) };
                        s.push_str(&format!("{t}  {who}  {:9} {}  {from}{}{times}{raw}\n", topic.title(), r.subject, r.value));
                        for l in r.text.lines().filter(|_| r.text.contains('\n')) {
                            s.push_str(&format!("                     {l}\n"));
                        }
                        continue;
                    }
                    let val = match &r.from {
                        Some(f) => format!("{f} → {} (×{})", r.value, r.count),
                        None => r.value.clone(),
                    };
                    s.push_str(&format!("{t}  {who}  {:9} {}  {}\n", r.category.label(), r.subject, val));
                }
            }
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use open_stomp::DeviceState;

    #[test]
    fn knob_sweep_merges_into_one_row() {
        let mut st = DeviceState::default();
        let mut log = LogBook::default();
        let t = Local::now();
        for (i, v) in [10u8, 20, 30, 40].into_iter().enumerate() {
            let at = t + chrono::Duration::milliseconds(100 * i as i64);
            log.push_event(at, st.apply(&[0xB0, 0x12, v], Origin::Pedal));
        }
        // a different knob starts a new row
        log.push_event(t, st.apply(&[0xB0, 0x13, 5], Origin::Pedal));
        assert_eq!(log.rows.len(), 2);
        assert_eq!(log.rows[0].count, 4);
        assert_eq!(log.rows[0].from.as_deref(), Some("10"));
        assert_eq!(log.rows[0].value, "40");
    }

    #[test]
    fn open_stomp_rows_merge_and_are_filtered() {
        let mut log = LogBook::default();
        let e = |topic, subject: &str, from: &str, value: &str, merge| Entry { from: Some(from.into()), merge, ..Entry::new(topic, subject, value) };
        log.push_entry(e(Topic::Effects, "drive", "0.1", "0.2", true));
        log.push_entry(e(Topic::Readings, "DSP 40%", "", "", false));
        log.push_entry(e(Topic::Effects, "drive", "0.2", "0.5", true));
        log.push_entry(e(Topic::Problems, "Dropout", "", "1", false));
        log.push_entry(e(Topic::Problems, "Dropout", "", "2", false));
        assert_eq!(log.rows.len(), 4);
        assert_eq!((log.rows[0].from.as_deref(), log.rows[0].value.as_str(), log.rows[0].count), (Some("0.1"), "0.5", 2));
        let seen = |f: &Filter| log.rows.iter().filter(|r| f.accepts(r)).count();
        assert_eq!((seen(&Filter::default()), seen(&Filter { topics: vec![Topic::Problems], ..Filter::default() })), (3, 2));
        assert!(log.export_text(&Filter::default()).contains("drive  0.1 → 0.5 (×2)"));
        // full: the readings go first
        for _ in 0..MAX_ROWS {
            log.push_entry(e(Topic::Readings, "DSP", "", "", false));
        }
        assert!(log.rows.len() <= MAX_ROWS && log.rows.iter().filter(|r| r.topic == Some(Topic::Problems)).count() == 2);
    }

    #[test]
    fn preset_changes_do_not_merge() {
        let mut st = DeviceState::default();
        let mut log = LogBook::default();
        log.push_event(Local::now(), st.apply(&[0xC0, 1], Origin::Pedal));
        log.push_event(Local::now(), st.apply(&[0xC0, 2], Origin::Pedal));
        assert_eq!(log.rows.len(), 2);
    }
}
