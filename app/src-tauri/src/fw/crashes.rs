//! How the pedal is: the crashes and hangs it has saved (build 171: `crashlog`), why the last shell stopped (build 192: `shwhy`), and its update
//! mode (build 202: `loader`).

use super::*;

/// The first build with a list of them (before, one record that only its own screen showed), and with `shwhy`.
const CRASHES: u32 = 171;
const SHELL_WHY: u32 = 192;
/// The first build that checks update mode, and can mend it.
const LOADER: u32 = 202;
/// The first build whose `events on` is known to work here.
const EVENTS: u32 = 64;

/// `crashlog <i>`.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Crash {
    /// It hung (the main loop stopped), else it crashed.
    pub hang: bool,
    pub build: u32,
    /// How long the pedal had run.
    pub ms: u64,
    /// The DSP's load then, %.
    pub dsp: Option<f64>,
    /// Where: the program counter.
    pub pc: String,
    /// The pedal's own line, for a bug report.
    pub text: String,
}

fn parse(line: &str) -> Option<Crash> {
    let f = fw_fx::fields(line, "crashlog")?;
    let get = |k: &str| f.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
    Some(Crash {
        hang: get("kind")? == "hang",
        build: get("build")?.parse().ok()?,
        ms: get("ms")?.parse().ok()?,
        dsp: get("dsp").and_then(|v| v.parse().ok()),
        pc: get("pc")?.to_string(),
        text: line.to_string(),
    })
}

impl Worker {
    /// After everything was read on connecting: what only the log and the Crash Log want.
    pub(super) fn hello(&mut self) -> Io<()> {
        if let Some(v) = self.state().version.clone() {
            fw_log::push(Entry::new(Topic::System, "Firmware", v));
        }
        if self.state().doom {
            return Ok(());
        }
        // (over Bluetooth every line takes the place of another: the status line says it there)
        if !self.bluetooth() && self.build() >= EVENTS {
            self.with_link(|l| l.ask("events on", Duration::from_secs(2)))?.ok();
        }
        self.read_crashes()?;
        self.read_loader()?;
        self.shell_why()
    }

    fn read_loader(&mut self) -> Io<()> {
        if self.build() < LOADER {
            return Ok(());
        }
        let state = self.with_link(|l| l.line("loader", |x| x.strip_prefix("loader state=").map(|s| s.trim().to_string())))?;
        match state.as_deref() {
            Some("damaged") => fw_log::push(Entry::new(Topic::Problems, "Update mode is damaged", "its spare copy is good: repair it on Status & Backup")),
            Some("other") => fw_log::push(Entry::new(Topic::System, "Update mode", "a version this firmware doesn't know")),
            _ => {}
        }
        self.set(|s| s.loader = state);
        self.emit();
        Ok(())
    }

    pub(super) fn loader_repair(&mut self) -> Io<Outcome> {
        if self.build() < LOADER || self.bluetooth() {
            return Ok(Some(Err("Repairing update mode needs the USB cable and Open Stomp build 202 or later.".into())));
        }
        self.busy("Repairing update mode: don't switch the pedal off".into());
        let r = self.with_link(|l| l.ask("loader repair", Duration::from_secs(20)))?;
        self.read_loader()?;
        Ok(Some(match r {
            Ok(_) => Ok("Update mode works again: it was checked after the repair.".into()),
            Err(_) => Err(match self.state().loader.as_deref() {
                Some("ok") => "There is nothing to repair: update mode is fine.".into(),
                Some("damaged") => "The repair didn't work: the pedal's memory may be worn there. Don't install firmware now, and try again.".into(),
                _ => "The pedal has no good spare copy of update mode, so nothing was changed.".to_string(),
            }),
        }))
    }

    pub(super) fn read_crashes(&mut self) -> Io<()> {
        if self.build() < CRASHES {
            return Ok(());
        }
        let n = self.with_link(|l| l.line("crashlog", |x| x.strip_prefix("crashlog n=")?.trim().parse::<usize>().ok()))?;
        let Some(n) = n else { return Ok(()) };
        let mut list = Vec::new();
        for i in 1..=n.min(64) {
            // (a damaged one: `err crashlog damaged`, the others are still there)
            if let Some(c) = self.with_link(|l| l.command(&format!("crashlog {i}"), Duration::from_secs(2), |x| x.starts_with("crashlog i=") || proto::is_reply_end(x)))?.last().and_then(|x| parse(x)) {
                list.push(c);
            }
        }
        let had = self.state().crashes.clone().unwrap_or_default();
        for c in list.iter().filter(|c| !had.contains(c)) {
            fw_log::push(Entry { raw: c.text.clone(), ..Entry::new(Topic::Problems, if c.hang { "Saved hang" } else { "Saved crash" }, format!("build {}, after {} s", c.build, c.ms / 1000)) });
        }
        self.set(|s| s.crashes = Some(list));
        self.emit();
        Ok(())
    }

    pub(super) fn clear_crashes(&mut self) -> Io<Outcome> {
        let r = self.with_link(|l| l.ask("crashlog clear", Duration::from_secs(5)))?;
        self.read_crashes()?;
        Ok(Some(r.map(|_| "Deleted the saved crashes.".to_string())))
    }

    /// Why the last shell stopped, if one did since the pedal started.
    pub(super) fn shell_why(&mut self) -> Io<()> {
        if self.build() < SHELL_WHY {
            return Ok(());
        }
        let Some(line) = self.with_link(|l| l.line("shwhy", |x| x.starts_with("shwhy ").then(|| x.to_string())))? else { return Ok(()) };
        let f = fw_fx::fields(&line, "shwhy").unwrap_or_default();
        let n = |k: &str| f.iter().find(|(n, _)| n == k).and_then(|(_, v)| v.parse::<u32>().ok()).unwrap_or(0);
        if n("n") > 0 {
            let name = self.shell(n("num")).map_or_else(|| "A shell".into(), |s| s.name);
            let why = match n("why") { 1 => "it crashed", 2 => "it took too long", _ => "it ended" };
            fw_log::push(Entry { raw: line, ..Entry::new(Topic::Problems, format!("{name} stopped"), why) });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_crash() {
        let l = "crashlog i=1 kind=fault build=185 ms=3312000 exc=3 pc=32206574 lr=0001f665 xpsr=21000000 cfsr=00008200 hfsr=40000000 mmfar=0 bfar=006c6164 icsr=0 regs=1,2,3,4,5 irqs=0,0,0,0,0 dsp=41.2 code=0";
        let c = parse(l).unwrap();
        assert_eq!((c.hang, c.build, c.ms, c.dsp, c.pc.as_str(), c.text.as_str()), (false, 185, 3_312_000, Some(41.2), "32206574", l));
        assert!(parse("err crashlog damaged").is_none() && parse("crashlog n=2").is_none());
    }
}
