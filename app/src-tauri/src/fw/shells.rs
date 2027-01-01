//! UI shells (`shlist`, `shinfo`, `shput`, `shdel`, `shrestore`, `shsel`, `shget`, `shset`): which there are, which draws the screens,
//! and its settings. The file and the replies: fw_shell.rs.

use std::borrow::Cow;

use super::*;
use crate::fw_shell::{self as sh, Shell, Shells, Target};

/// How often the choice and its settings are looked at again: they can change on the pedal, and a shell that fails is
/// left for Original by itself.
const EVERY: Duration = Duration::from_secs(5);
const EVERY_BLE: Duration = Duration::from_secs(30);

/// What this pedal runs, for checking a file.
pub(super) fn target(s: &FwState) -> Target {
    let l = s.shells.as_ref();
    Target {
        format: l.and_then(|l| l.format),
        abi: l.and_then(|l| l.abi),
        max: l.and_then(|l| l.max),
        model: s.version.as_deref().and_then(|v| fw_data::parse_version(v).1).filter(|&m| m != 0),
    }
}

/// The pedal's complaint about a shell, in words ("shput crc" → why).
fn reason(cmd: &str, e: &str) -> String {
    sh::why(e.strip_prefix(cmd).unwrap_or(e))
}

impl Worker {
    /// `shlist`: Ok(None) older firmware, Err(()) no answer.
    fn shell_head(&mut self) -> Io<Result<Option<sh::Head>, ()>> {
        for _ in 0..READ_TRIES {
            let lines = self.with_link(|l| l.command("shlist", Duration::from_secs(2), |x| sh::parse_shlist(x).is_some() || proto::is_reply_end(x)))?;
            match lines.last() {
                Some(l) if l.starts_with('?') => return Ok(Ok(None)),
                Some(l) => {
                    if let Some(h) = sh::parse_shlist(l) {
                        return Ok(Ok(Some(h)));
                    }
                }
                None => {}
            }
        }
        Ok(Err(()))
    }

    /// The shells on the pedal. As with the modules, only `? shlist` means older firmware, and a list that can't be read
    /// whole leaves the one there was.
    pub(super) fn read_shells(&mut self) -> Io<()> {
        self.shells_at = Instant::now();
        let head = match self.shell_head()? {
            Ok(Some(h)) => h,
            Ok(None) => {
                self.set(|s| s.shells = None);
                return Ok(());
            }
            Err(()) => return Ok(()),
        };
        let mut list = Vec::new();
        for i in 0..head.count.min(sh::LIST_MOST) {
            self.between()?;
            let mut got = None;
            for _ in 0..READ_TRIES {
                got = self.with_link(|l| l.line(&format!("shinfo {i}"), sh::parse_shinfo))?;
                if got.is_some() {
                    break;
                }
            }
            let Some(s) = got else { return Ok(()) };
            list.push(s);
        }
        let values = self.shell_values(head.cur)?.unwrap_or_default();
        self.shell_sum = head.sum;
        self.set(|s| s.shells = Some(Shells { most: head.most, max: head.max, format: head.format, abi: head.abi, big: head.big, cur: head.cur, list, values }));
        self.shells_at = Instant::now();
        Ok(())
    }

    /// Shared storage: what the shells took or left changes how much room the effects have.
    pub(super) fn room_for_effects(&mut self) -> Io<()> {
        self.read_places()?;
        if self.state().fx_store.as_ref().is_none_or(|s| s.big.is_none()) {
            return Ok(());
        }
        if let Some(now) = self.with_link(|l| l.line("fxlist", fw_fx::parse_fxlist))? {
            self.set(|s| {
                if let Some(f) = &mut s.fx_store {
                    (f.free, f.big) = (now.free, now.big);
                }
            });
        }
        Ok(())
    }

    /// ... and the other way round.
    pub(super) fn room_for_shells(&mut self) -> Io<()> {
        if self.state().shells.as_ref().is_none_or(|s| s.big.is_none()) {
            return Ok(());
        }
        if let Ok(Some(head)) = self.shell_head()? {
            self.set(|s| {
                if let Some(l) = &mut s.shells {
                    l.big = head.big;
                }
            });
        }
        Ok(())
    }

    /// `shget`: a shell's values (Original has none).
    fn shell_values(&mut self, num: u32) -> Io<Option<BTreeMap<String, i32>>> {
        if num == 0 {
            return Ok(Some(BTreeMap::new()));
        }
        self.with_link(|l| l.line(&format!("shget {num}"), |x| sh::parse_shget(x).filter(|(n, _)| *n == num).map(|(_, v)| v)))
    }

    /// Now and then: is the list, the choice or a value another one now? True: something to show.
    pub(super) fn shells_due(&mut self) -> Io<bool> {
        let every = if self.bluetooth() { EVERY_BLE } else { EVERY };
        if self.shells_at.elapsed() < every {
            return Ok(false);
        }
        self.shells_at = Instant::now();
        let Some(had) = self.state().shells.clone() else { return Ok(false) };
        let Ok(Some(head)) = self.shell_head()? else { return Ok(false) };
        if head.sum != self.shell_sum || head.cur != had.cur || head.count != had.list.len() {
            self.read_shells()?;
        } else if let Some(v) = self.shell_values(head.cur)? {
            self.set(|s| {
                if let Some(l) = &mut s.shells {
                    l.values = v;
                }
            });
        }
        let now = self.state().shells.clone().unwrap_or_default();
        if now.cur != had.cur || now.list.iter().any(|s| s.off && had.list.iter().any(|h| h.num == s.num && !h.off)) {
            // (what was said about the choice before isn't so any more)
            let stopped = self.shell(had.cur).filter(|s| s.off).map(|s| Message::of(Err(format!("{} stopped: it failed. The pedal shows {} now.", s.name, self.shell_name(if now.cur == s.num { 0 } else { now.cur })))));
            let why = stopped.is_some();
            self.set(|s| s.message = stopped);
            if why {
                self.shell_why()?;
            }
        }
        Ok(now != had)
    }

    pub(super) fn shell(&self, num: u32) -> Option<Shell> {
        self.state().shells.as_ref()?.list.iter().find(|s| s.num == num).cloned()
    }

    /// Its name, if it is one of the storage's (not the firmware's own).
    pub(super) fn installed_shell(&self, num: u32) -> Option<String> {
        self.shell(num).filter(|s| !s.factory).map(|s| s.name)
    }

    fn shell_name(&self, num: u32) -> String {
        if num == 0 { "Original".into() } else { self.shell(num).map_or_else(|| "The shell".into(), |s| s.name) }
    }

    pub(super) fn shell_install(&mut self, path: &str) -> Io<Outcome> {
        let file = Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string());
        self.shell_send(&file, || sh::read(path).map(Cow::Owned))
    }

    /// One the Manager comes with.
    pub(super) fn shell_add(&mut self, id: &str) -> Io<Outcome> {
        self.shell_send(id, || sh::included_file(id).map(Cow::Borrowed).ok_or_else(|| "This Manager doesn't come with that shell.".into()))
    }

    fn shell_send(&mut self, file: &str, bytes: impl FnOnce() -> Result<Cow<'static, [u8]>, String>) -> Io<Outcome> {
        if self.state().shells.is_none() {
            return Ok(Some(Err("This pedal's firmware has no shells. Update the firmware to install one.".into())));
        }
        if self.bluetooth() {
            return Ok(Some(Err("Installing a shell needs the USB cable. It isn't possible over Bluetooth.".into())));
        }
        let bytes = match bytes() {
            Ok(b) => b,
            Err(e) => return Ok(Some(Err(e))),
        };
        let pedal = target(&self.state());
        let info = match sh::inspect(&bytes, pedal) {
            Ok(i) => i,
            Err(e) => return Ok(Some(Err(format!("{file}: {e}.")))),
        };
        if let Some(why) = &info.blocked {
            return Ok(Some(Err(format!("{} can't be installed: {why}.", info.name))));
        }
        let big = self.state().shells.as_ref().and_then(|l| l.big);
        if let Some(why) = fw_fx::no_room(big, bytes.len() as u32, "shell", self.one_storage()) {
            self.no_room("shell", &info.name, bytes.len());
            return Ok(Some(Err(format!("{} can't be installed: {why}.", info.name))));
        }
        self.busy(format!("Installing {}", info.name));
        let r = match self.with_link(|l| l.send_file("shput", None, &bytes, "")) {
            Ok(r) => r,
            Err(e) => {
                // (the list says it once the pedal is back: the connection may have gone after the last byte)
                self.cut_short = Some(format!("The connection was lost while installing {}. If it isn't in the list of shells, install it again.", info.name));
                return Err(e);
            }
        };
        if matches!(&r, Err(e) if e.ends_with("full")) && big.is_some() {
            self.no_room("shell", &info.name, bytes.len());
        }
        self.read_shells()?;
        self.room_for_effects()?;
        let cur = self.state().shells.as_ref().map_or(0, |l| l.cur);
        Ok(Some(match r {
            Ok(_) if self.shell(cur).is_some_and(|s| s.id == info.id) => Ok(format!("Installed {} (version {}).", info.name, info.version)),
            Ok(_) => Ok(format!("Installed {} (version {}). Choose Use to switch to it.", info.name, info.version)),
            Err(e) => Err(format!("The pedal didn't install {}: {}.", info.name, reason("shput", &e))),
        }))
    }

    pub(super) fn shell_delete(&mut self, num: u32) -> Io<Outcome> {
        let name = self.shell_name(num);
        let used = self.state().shells.as_ref().is_some_and(|l| l.cur == num);
        let r = self.with_link(|l| l.ask(&format!("shdel {num}"), Duration::from_secs(5)))?;
        self.read_shells()?;
        self.room_for_effects()?;
        Ok(Some(match r {
            Ok(_) if used => Ok(format!("Removed {name}. The pedal uses {} now.", self.shell_name(self.state().shells.as_ref().map_or(0, |l| l.cur)))),
            Ok(_) => Ok(format!("Removed {name}.")),
            Err(e) => Err(format!("The pedal didn't remove {name}: {}.", reason("shdel", &e))),
        }))
    }

    pub(super) fn shell_restore(&mut self, num: u32) -> Io<Outcome> {
        let name = self.shell_name(num);
        let r = self.with_link(|l| l.ask(&format!("shrestore {num}"), Duration::from_secs(5)))?;
        self.read_shells()?;
        Ok(Some(match r {
            Ok(_) => Ok(format!("Installed {name}. Choose Use to switch to it.")),
            Err(e) => Err(format!("The pedal didn't install {name}: {}.", reason("shrestore", &e))),
        }))
    }

    pub(super) fn shell_use(&mut self, num: u32) -> Io<Outcome> {
        let name = self.shell_name(num);
        let r = self.with_link(|l| l.ask(&format!("shsel {num}"), Duration::from_secs(5)))?;
        self.read_shells()?;
        // (which settings the page shows goes by the choice, and some are the pedal's own)
        self.settings_due = Some(Instant::now());
        Ok(match r {
            Ok(_) => Some(Ok(format!("The pedal uses {name} now."))),
            Err(e) => Some(Err(format!("The pedal can't use {name}: {}.", reason("shsel", &e)))),
        })
    }

    pub(super) fn shell_set(&mut self, num: u32, key: &str, value: i32) -> Io<Outcome> {
        if !sh::valid_key(key) {
            return Ok(Some(Err(format!("Not a shell's setting: {}", key.escape_debug()))));
        }
        let r = self.with_link(|l| l.ask(&format!("shset {num} {key} {value}"), Duration::from_secs(2)))?;
        match r {
            Ok(l) => {
                let took = sh::parse_shset(&l, key).unwrap_or(value);
                self.set(|s| {
                    if let Some(l) = s.shells.as_mut().filter(|l| l.cur == num) {
                        l.values.insert(key.to_string(), took);
                    }
                });
                Ok(None)
            }
            Err(e) => {
                self.read_shells()?;
                Ok(Some(Err(format!("{} didn't take the setting: {}.", self.shell_name(num), reason("shset", &e)))))
            }
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::tests::{Rig, Sim, ble_rig_sim, rig, rig_with, tempdir};
    use super::*;
    use crate::fw_fx;
    use crate::fw_shell::tests::{DASHBOARD, STAGE, changed};

    /// The simulated pedal's shells: num, line of `shinfo` after `i=`, values.
    pub struct SimShells {
        pub cur: u32,
        pub most: usize,
        pub list: Vec<SimShell>,
        /// `shput` / `shsel` / `shset` / `shdel` answer this instead.
        pub refuse: Option<&'static str>,
        /// Shared storage: `big=`.
        pub big: Option<u32>,
    }
    #[derive(Clone)]
    pub struct SimShell {
        num: u32,
        factory: bool,
        hidden: bool,
        off: bool,
        state: &'static str,
        rest: String,
        values: BTreeMap<u32, i32>,
    }

    impl SimShells {
        pub fn new() -> SimShells {
            SimShells { cur: 0, most: 10, refuse: None, big: None, list: vec![SimShell {
                num: fw_fx::number("open-stomp.new"),
                factory: true,
                hidden: false,
                off: false,
                state: "ok",
                rest: "id=open-stomp.new name=New%20Interface author=Open%20Stomp settings=2 s0=Style,1,0,0,3,0,1,,Aeon;Lofi;;Brutal s1=Size,2,2,-5,20,5,5,px,".into(),
                values: BTreeMap::from([(1, 3), (2, 10)]),
            }] }
        }
        pub fn answer(&mut self, cmd: &str, rest: &str) -> String {
            if let (Some(e), true) = (self.refuse, !matches!(cmd, "shlist" | "shinfo" | "shget")) {
                return format!("err {cmd} {e}");
            }
            let w: Vec<&str> = rest.split(' ').collect();
            let num: u32 = w[0].parse().unwrap_or(0);
            let at = self.list.iter().position(|s| s.num == num);
            match (cmd, at) {
                ("shlist", _) => {
                    let sum = self.list.iter().fold(7u32, |a, s| a.wrapping_mul(31) ^ s.num ^ s.off as u32 ^ (s.hidden as u32) << 1);
                    format!("shlist n={}/{} max=131008 format=1 abi=0 sum={sum:x} cur={}{}", self.list.len(), self.most, self.cur, self.big.map_or(String::new(), |b| format!(" big={b}")))
                }
                ("shinfo", _) => match self.list.get(num as usize) {
                    Some(s) => format!("shinfo i={num} num={} factory={} off={} hidden={} ver=1 abi=0 state={} size=35312 screens=1734 models=14 {}", s.num, s.factory as u8, s.off as u8, s.hidden as u8, s.state, s.rest),
                    None => "err shinfo index".into(),
                },
                ("shsel", None) if num == 0 => {
                    self.cur = 0;
                    "ok shsel num=0".into()
                }
                (_, None) => format!("err {cmd} no such shell"),
                ("shrestore", Some(i)) if self.list[i].hidden => {
                    self.list[i].hidden = false;
                    "ok shrestore".into()
                }
                ("shrestore", _) => "err shrestore no such shell".into(),
                (_, Some(i)) if self.list[i].hidden => format!("err {cmd} no such shell"),
                ("shsel", Some(i)) => {
                    self.list[i].off = false;
                    self.cur = num;
                    format!("ok shsel num={num}")
                }
                ("shdel", Some(i)) => {
                    if self.list[i].factory {
                        self.list[i].hidden = true;
                    } else {
                        self.list.remove(i);
                    }
                    if self.cur == num {
                        self.cur = 0;
                    }
                    "ok shdel".into()
                }
                ("shget", Some(i)) => self.list[i].values.iter().fold(format!("shget num={num}"), |l, (k, v)| l + &format!(" {k}={v}")),
                ("shset", Some(i)) => match self.list[i].values.get_mut(&w[1].parse().unwrap()) {
                    Some(v) => {
                        *v = w[2].parse().unwrap();
                        format!("ok shset num={num} {}={}", w[1], w[2])
                    }
                    None => "err shset no such setting".into(),
                },
                _ => format!("? {cmd}"),
            }
        }
        pub fn put(&mut self, f: &[u8]) -> String {
            if let Some(e) = self.refuse {
                return format!("err shput {e}");
            }
            let i = sh::inspect(f, Target::default()).unwrap();
            let num = fw_fx::number(&i.id);
            self.list.retain(|s| s.num != num);
            self.list.push(SimShell {
                num,
                factory: false,
                hidden: false,
                off: false,
                state: "ok",
                rest: format!("id={} name={} author=Open%20Stomp settings=1 s0=Colours,1,0,0,1,0,1,,A;B", i.id, i.name.replace(' ', "%20")),
                values: BTreeMap::from([(1, 0)]),
            });
            format!("ok shput num={num} id={}", i.id)
        }
    }

    /// The commands about shells since the last look.
    fn got_since(r: &Rig, start: &str) -> Vec<String> {
        r.got().into_iter().filter(|c| c.starts_with(start)).collect()
    }

    const NEW: &str = "open-stomp.new";
    const BIG: &str = "open-stomp.stage";

    fn sim() -> Sim {
        let mut s = Sim::new();
        s.shells = Some(SimShells::new());
        s.version = Some("1.3.0 build 190 model=2".into());
        s
    }
    fn file(dir: &str, bytes: &[u8]) -> String {
        let p = tempdir(dir).join("a.osshell");
        std::fs::write(&p, bytes).unwrap();
        p.to_string_lossy().into_owned()
    }
    fn shells(r: &Rig) -> Shells {
        r.state().shells.unwrap()
    }
    fn said(r: &Rig) -> (String, bool) {
        let m = r.state().message.unwrap();
        (m.text, m.error)
    }

    #[test]
    fn shared_storage_says_what_fits() {
        let mut sim = SimShells::new();
        sim.big = Some(8128);
        let fx = Some((100_000, 8128));
        let mut pedal = Sim::with_effects();
        (pedal.shells, pedal.fx_room) = (Some(sim), fx);
        let mut r = rig_with(pedal);
        assert_eq!(shells(&r).big, Some(8128));
        r.got();
        let path = tempdir("sh-pool").join("s.osshell").to_string_lossy().into_owned();
        std::fs::write(&path, STAGE).unwrap();
        r.w.run_job(Job::ShellInstall { path: path.clone() });
        let m = r.state().message.unwrap();
        assert!(m.error && m.text.contains("the largest shell that fits now is 7.9 KB"), "{}", m.text);
        assert!(!r.got().iter().any(|c| c.starts_with("shput")), "not sent");
        // room again: it goes in, and the effects' room is read again
        r.sim.lock().unwrap().shells.as_mut().unwrap().big = Some(131_008);
        r.w.run_job(Job::Refresh);
        r.got();
        r.sim.lock().unwrap().fx_room = Some((60_000, 4032));
        r.w.run_job(Job::ShellInstall { path });
        assert!(!r.state().message.unwrap().error);
        assert_eq!(r.state().fx_store.unwrap().big, Some(4032));
    }

    #[test]
    fn read_on_connecting() {
        let r = rig_with(sim());
        let got = r.got();
        assert!(got.windows(3).any(|w| w == ["shlist", "shinfo 0", "settings"]), "Original has no values: {got:?}");
        let s = shells(&r);
        assert_eq!((s.cur, s.most, s.max, s.list.len()), (0, 10, Some(131_008), 1));
        assert!(s.list[0].factory && s.list[0].name == "New Interface" && s.list[0].settings.len() == 2);
        assert_eq!(target(&r.state()), Target { format: Some(1), abi: Some(0), max: Some(131_008), model: Some(2) });
        // older firmware: one question, and the settings as they were
        let old = rig();
        assert!(old.state().shells.is_none());
        assert_eq!(old.got().iter().filter(|c| c.starts_with("sh")).count(), 1);
    }

    #[test]
    fn a_reply_that_doesnt_come_is_asked_for_again() {
        let mut s = sim();
        s.deaf = BTreeMap::from([("shlist".into(), 1), ("shinfo 0".into(), 1)]);
        let r = rig_with(s);
        assert_eq!(shells(&r).list.len(), 1);
    }

    #[test]
    fn choosing_and_its_settings() {
        let mut r = rig_with(sim());
        let new = fw_fx::number(NEW);
        r.got();
        r.w.run_job(Job::ShellUse { num: new });
        assert_eq!(r.got(), [format!("shsel {new}"), "shlist".into(), "shinfo 0".into(), format!("shget {new}")]);
        assert_eq!(said(&r), ("The pedal uses New Interface now.".into(), false));
        assert_eq!(shells(&r).values, BTreeMap::from([("1".into(), 3), ("2".into(), 10)]));

        // a drag: only its last value goes
        r.w.batch((11..=15).map(|v| Job::ShellSet { num: new, key: "2".into(), value: v }).collect());
        assert_eq!(r.got(), [format!("shset {new} 2 15")]);
        assert_eq!(shells(&r).values["2"], 15);
        r.w.run_job(Job::ShellSet { num: new, key: "9".into(), value: 1 });
        assert!(said(&r).1 && said(&r).0.contains("no such setting"));
        r.got();
        r.w.run_job(Job::ShellSet { num: new, key: "2 3\nshdel".into(), value: 1 });
        assert!(r.got().is_empty() && said(&r).1, "nothing but a key is sent");

        r.w.run_job(Job::ShellUse { num: 0 });
        assert_eq!((shells(&r).cur, shells(&r).values.len()), (0, 0));
        assert_eq!(said(&r).0, "The pedal uses Original now.");
        for (e, says) in [("made for newer firmware", "Update the pedal"), ("not made for this pedal", "this pedal"), ("failed", "didn't start")] {
            r.sim.lock().unwrap().shells.as_mut().unwrap().refuse = Some(e);
            r.w.run_job(Job::ShellUse { num: new });
            assert!(said(&r).1 && said(&r).0.contains(says), "{}", said(&r).0);
        }
    }

    #[test]
    fn installing_and_removing() {
        let mut r = rig_with(sim());
        r.got();
        let path = file("sh-install", STAGE);
        r.w.run_job(Job::ShellInstall { path: path.clone() });
        assert_eq!(r.got()[0], format!("shput {} {}", STAGE.len(), fw_convert::crc32(STAGE)));
        assert_eq!(said(&r), ("Installed Big Stage (version 2). Choose Use to switch to it.".into(), false));
        assert_eq!(shells(&r).list.len(), 2);
        let num = fw_fx::number(BIG);
        r.w.run_job(Job::ShellUse { num });
        r.w.run_job(Job::ShellInstall { path });
        assert_eq!((shells(&r).list.len(), said(&r).0.as_str()), (2, "Installed Big Stage (version 2)."), "the same one again, in use");

        r.w.run_job(Job::ShellDelete { num });
        assert_eq!(said(&r), ("Removed Big Stage. The pedal uses Original now.".into(), false));
        assert_eq!((shells(&r).cur, shells(&r).list.len()), (0, 1));
        r.w.run_job(Job::ShellDelete { num });
        assert!(said(&r).1);
    }

    #[test]
    fn files_that_arent_sent() {
        let mut r = rig_with(sim());
        r.got();
        let cut = &STAGE[..1000];
        for (dir, bytes, says) in [
            ("sh-cut", cut.to_vec(), "cut short"),
            ("sh-wav", b"RIFF0000WAVEfmt ".to_vec(), "not an Open Stomp shell"),
            ("sh-newer", changed(DASHBOARD, |b| b[6] = 1), "newer firmware"),
            ("sh-model", changed(DASHBOARD, |b| b[48] = 1 << 3), "this pedal"),
        ] {
            r.w.run_job(Job::ShellInstall { path: file(dir, &bytes) });
            assert!(said(&r).1 && said(&r).0.contains(says), "{}", said(&r).0);
        }
        r.w.run_job(Job::ShellInstall { path: "/nonexistent/a.osshell".into() });
        assert!(said(&r).0.contains("Couldn't read"));
        assert!(r.got().is_empty(), "nothing sent");
        // the pedal's own no
        r.sim.lock().unwrap().shells.as_mut().unwrap().refuse = Some("full");
        r.w.run_job(Job::ShellInstall { path: file("sh-full", STAGE) });
        assert!(said(&r).0.contains("Remove a shell first"), "{}", said(&r).0);
        let mut old = rig();
        old.got();
        old.w.run_job(Job::ShellInstall { path: file("sh-old", STAGE) });
        assert!(old.got().is_empty() && said(&old).0.contains("Update the firmware"));
    }

    #[test]
    fn a_connection_lost_while_installing() {
        let mut s = sim();
        s.cut_at = Some(9000);
        let mut r = rig_with(s);
        r.w.run_job(Job::ShellInstall { path: file("sh-lost", STAGE) });
        assert!(!r.state().connected);
        assert!(said(&r).1 && said(&r).0.contains("lost while installing Big Stage"), "{}", said(&r).0);
        r.sim.lock().unwrap().unplugged = false;
        r.w.connect();
        assert!(r.state().connected && shells(&r).list.len() == 1);
        assert!(said(&r).0.contains("lost while installing Big Stage"), "still said once the pedal is back");
        r.w.lost();
        r.w.connect();
        assert!(r.state().message.is_none(), "but not a second time");
    }

    #[test]
    fn changes_on_the_pedal_are_noticed() {
        let mut r = rig_with(sim());
        let new = fw_fx::number(NEW);
        let later = |r: &mut Rig| {
            r.w.shells_at = Instant::now().checked_sub(EVERY).unwrap();
            r.w.poll(Duration::from_millis(1));
        };
        r.got();
        later(&mut r);
        assert_eq!(got_since(&r, "sh"), ["shlist"], "nothing new: one short question");
        r.sim.lock().unwrap().shells.as_mut().unwrap().cur = new;
        later(&mut r);
        assert_eq!((shells(&r).cur, shells(&r).values["2"]), (new, 10));
        r.sim.lock().unwrap().shells.as_mut().unwrap().list[0].values.insert(2, 15);
        r.got();
        later(&mut r);
        assert_eq!(got_since(&r, "sh"), ["shlist".to_string(), format!("shget {new}")]);
        assert_eq!(shells(&r).values["2"], 15);
        // it failed: Original is back, and the shell stays off until it is chosen again
        {
            let mut s = r.sim.lock().unwrap();
            let l = s.shells.as_mut().unwrap();
            (l.cur, l.list[0].off) = (0, true);
        }
        later(&mut r);
        assert!(shells(&r).cur == 0 && shells(&r).list[0].off);
        assert_eq!(said(&r), ("New Interface stopped: it failed. The pedal shows Original now.".into(), true));
        r.w.run_job(Job::ShellUse { num: new });
        assert!(shells(&r).cur == new && !shells(&r).list[0].off);
        r.sim.lock().unwrap().shells.as_mut().unwrap().cur = 0;
        later(&mut r);
        assert!(shells(&r).cur == 0 && r.state().message.is_none(), "chosen on the pedal: “uses New Interface now” goes");
    }

    #[test]
    fn over_bluetooth() {
        let (mut r, _) = ble_rig_sim(fw_ble::tests::FakeModule::new(5000, 64).v50(), sim());
        assert_eq!(shells(&r).list.len(), 1, "listed");
        let new = fw_fx::number(NEW);
        r.w.run_job(Job::ShellUse { num: new });
        r.w.run_job(Job::ShellSet { num: new, key: "2".into(), value: 20 });
        assert_eq!(shells(&r).values["2"], 20);
        r.got();
        r.w.run_job(Job::ShellInstall { path: "/nonexistent/a.osshell".into() });
        assert!(r.got().is_empty() && said(&r).0.contains("USB cable"));
    }

    #[test]
    fn the_firmwares_own_goes_and_comes_back() {
        let mut r = rig_with(sim());
        let new = fw_fx::number(NEW);
        r.w.run_job(Job::ShellUse { num: new });
        r.w.run_job(Job::ShellDelete { num: new });
        assert!(shells(&r).cur == 0 && shells(&r).list[0].hidden && said(&r).0.contains("uses Original now"), "{:?}", said(&r));
        r.w.run_job(Job::ShellRestore { num: new });
        assert!(!shells(&r).list[0].hidden && !said(&r).1);
        r.w.run_job(Job::ShellRestore { num: new });
        assert!(said(&r).1, "it is there already");
    }

    #[test]
    fn one_the_manager_comes_with() {
        let mut r = rig_with(sim());
        r.w.run_job(Job::ShellAdd { id: BIG.into() });
        assert_eq!(said(&r), ("Installed Big Stage (version 2). Choose Use to switch to it.".into(), false));
        assert!(shells(&r).list.iter().any(|s| s.id == BIG));
        r.w.run_job(Job::ShellAdd { id: "open-stomp.other".into() });
        assert!(said(&r).1);
    }

    #[test]
    fn jobs_from_the_frontend() {
        let j = |t: &str| serde_json::from_str::<Job>(t).unwrap();
        assert!(matches!(j(r#"{"type":"shellInstall","path":"/x/a.osshell"}"#), Job::ShellInstall { path } if path == "/x/a.osshell"));
        assert!(matches!(j(r#"{"type":"shellAdd","id":"a.b"}"#), Job::ShellAdd { id } if id == "a.b"));
        assert!(matches!(j(r#"{"type":"shellRestore","num":7}"#), Job::ShellRestore { num: 7 }));
        assert!(matches!(j(r#"{"type":"shellUse","num":0}"#), Job::ShellUse { num: 0 }));
        assert!(matches!(j(r#"{"type":"shellDelete","num":8754321}"#), Job::ShellDelete { num: 8_754_321 }));
        assert!(matches!(j(r#"{"type":"shellSet","num":9,"key":"4","value":-5}"#), Job::ShellSet { num: 9, value: -5, .. }));
    }
}
