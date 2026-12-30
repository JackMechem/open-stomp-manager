//! Doom on the pedal (firmware build 189, USB only): the game's image, which the Manager comes with, and the player's own
//! data file (a WAD) go to the looper's memory (`doom load`, `loopwrite`), then `doom <bytes>` starts it. While it runs the
//! pedal answers `err doom is running` to everything but `doom` and `doom stop`; it ends with a restart of the pedal.

use super::*;
use std::borrow::Cow;

/// The first build that takes it.
pub const DOOM_BUILD: u32 = 189;
/// The pedal's answer to any command while the game runs.
const RUNNING: &str = "doom is running";
const IMAGE: &[u8] = include_bytes!("../../doom/doom.bin");
/// Where they go, and the most a WAD can be (open-stomp-firmware, firmware/doom/doom_abi.h).
const CODE_AT: u32 = 0x8080_0000;
const WAD_AT: u32 = 0x80B0_0000;
const WAD_MAX: usize = 15 * 1024 * 1024;
/// Bytes per `loopwrite`.
const PIECE: usize = 32_704;

/// Whether these bytes are a whole game's data.
pub fn check_wad(b: &[u8]) -> Result<(), String> {
    if b.starts_with(b"PWAD") {
        return Err("it is an add-on for Doom (a PWAD), not a whole game. Choose the game's own file, such as doom1.wad".into());
    }
    if !b.starts_with(b"IWAD") || b.len() < 12 {
        return Err("it isn't a Doom game file (an IWAD, such as doom1.wad)".into());
    }
    if b.len() > WAD_MAX {
        return Err(format!("it is too big: {:.1} MB, and the pedal has room for 15 MB", b.len() as f64 / 1_048_576.0));
    }
    let word = |at: usize| u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) as u64;
    if word(4) == 0 || word(8) + 16 * word(4) > b.len() as u64 {
        return Err("it is damaged or cut short".into());
    }
    Ok(())
}

impl Worker {
    /// On connecting: is the game running? Then nothing else can be asked.
    pub(super) fn doom_seen(&self, version: &Result<String, String>) -> bool {
        let on = matches!(version, Err(e) if e.contains(RUNNING));
        self.set(|s| s.doom = on);
        on
    }

    pub(super) fn doom(&mut self, path: &str) -> Io<Outcome> {
        if let Err(e) = self.data_ready(DOOM_BUILD, "Doom") {
            return Ok(Some(Err(e)));
        }
        let wad = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) => return Ok(Some(Err(format!("Couldn't read {path}: {e}")))),
        };
        if let Err(e) = check_wad(&wad) {
            let name = Path::new(path).file_name().map_or(path.into(), |n| n.to_string_lossy());
            return Ok(Some(Err(format!("{name} can't be used: {e}."))));
        }
        let base = match self.with_link(|l| l.ask("doom load", Duration::from_secs(3)))? {
            Ok(l) => l.split("base=").nth(1).and_then(|b| b.trim().parse::<u32>().ok()).filter(|b| *b <= CODE_AT && b.is_multiple_of(2)),
            Err(e) => return Ok(Some(Err(format!("The pedal didn't take Doom: {e}")))),
        };
        let Some(base) = base else { return Ok(Some(Err("The pedal's answer made no sense. Update its firmware and the Manager.".into()))) };
        let total = IMAGE.len() + wad.len();
        let mut done = 0;
        for (at, bytes) in [(CODE_AT, IMAGE), (WAD_AT, &wad[..])] {
            for (k, piece) in bytes.chunks(PIECE).enumerate() {
                if self.shared.cancel.load(Ordering::SeqCst) {
                    let _ = self.with_link(|l| l.ask("loop clear", Duration::from_secs(2)))?;
                    return Ok(Some(Err("Sending Doom was cancelled. The pedal is as it was, with an empty looper.".into())));
                }
                self.show_progress(format!("Sending Doom: {}%", done * 100 / total), done, total, true);
                let mut data = Cow::Borrowed(piece);
                if data.len() % 2 == 1 {
                    data.to_mut().push(0); // (whole samples)
                }
                let sample = (at - base) / 2 + (k * PIECE / 2) as u32;
                let mut r = Ok(String::new());
                for _ in 0..3 {
                    r = self.with_link(|l| l.send_file("loopwrite", Some(sample), &data, ""))?;
                    if !matches!(&r, Err(e) if e.ends_with("crc")) {
                        break;
                    }
                }
                if let Err(e) = r {
                    return Ok(Some(Err(format!("Sending Doom failed: {e}. Try again."))));
                }
                done += piece.len();
            }
        }
        Ok(Some(match self.with_link(|l| l.ask(&format!("doom {}", wad.len()), Duration::from_secs(3)))? {
            Ok(_) => {
                self.set(|s| s.doom = true);
                Ok("Doom is running on the pedal.".into())
            }
            Err(e) => Err(format!("The pedal didn't start Doom: {e}")),
        }))
    }

    /// The pedal restarts, so its answer (none) says nothing.
    pub(super) fn doom_stop(&mut self) -> Io<Outcome> {
        self.with_link(|l| l.write(b"doom stop\n"))?;
        Ok(Some(Ok("The pedal is restarting.".into())))
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::*;
    use super::*;

    fn wad(len: usize) -> Vec<u8> {
        let mut b = vec![7u8; len];
        b[..4].copy_from_slice(b"IWAD");
        b[4..8].copy_from_slice(&2u32.to_le_bytes());
        b[8..12].copy_from_slice(&(len as u32 - 32).to_le_bytes());
        b
    }

    fn file(dir: &str, bytes: &[u8]) -> String {
        let p = tempdir(dir).join("doom1.wad");
        std::fs::write(&p, bytes).unwrap();
        p.to_string_lossy().into_owned()
    }

    fn sim(build: u32) -> Sim {
        let mut s = Sim::new();
        s.doom = Some(SimDoom::default());
        s.version = Some(format!("1.2.2 build {build} model=3"));
        s
    }

    #[test]
    fn the_image_is_the_games() {
        assert!(IMAGE.starts_with(b"DOOM"));
        assert_eq!(u32::from_le_bytes(IMAGE[4..8].try_into().unwrap()), 1, "its interface with the firmware");
        assert!(IMAGE.len() < 1 << 20);
    }

    #[test]
    fn files_that_arent_a_game() {
        assert!(check_wad(&wad(70_001)).is_ok());
        let mut p = wad(500);
        p[0] = b'P';
        assert!(check_wad(&p).unwrap_err().contains("add-on"));
        assert!(check_wad(b"RIFF").unwrap_err().contains("isn't"));
        assert!(check_wad(b"IWAD").unwrap_err().contains("isn't"));
        assert!(check_wad(&wad(70_000)[..60_000]).unwrap_err().contains("cut short"));
        assert!(check_wad(&wad(WAD_MAX + 1)).unwrap_err().contains("too big"));
    }

    #[test]
    fn sent_started_and_stopped() {
        let mut r = rig_with(sim(DOOM_BUILD));
        let w = wad(70_001);
        r.got();
        r.sim.lock().unwrap().doom.as_mut().unwrap().garble = 1;
        r.w.run_job(Job::Doom { path: file("doom-go", &w) });
        assert_eq!(r.state().message.as_ref().map(|m| (m.text.as_str(), m.error)), Some(("Doom is running on the pedal.", false)));
        assert!(r.state().doom);
        {
            let s = r.sim.lock().unwrap();
            let d = s.doom.as_ref().unwrap();
            assert!(d.running);
            let part = |at: u32, n: usize| (0..n as u32).map(|i| d.mem.get(&(at + i)).copied().unwrap_or(0xEE)).collect::<Vec<u8>>();
            assert!(part(CODE_AT, IMAGE.len()) == IMAGE && part(WAD_AT, w.len()) == w);
        }
        // nothing else goes to the pedal meanwhile
        r.got();
        r.w.batch(vec![Job::Set { key: "drive".into(), value: "0.5".into() }, Job::Refresh]);
        r.w.poll(Duration::from_millis(1));
        assert!(r.got().is_empty() && r.state().message.unwrap().text.contains("Doom is running"));
        // the Manager started again: it sees the game
        r.w.lost();
        assert!(!r.state().doom);
        r.w.connect();
        assert!(r.state().doom && r.state().connected);
        r.got();
        r.w.run_job(Job::DoomStop);
        assert_eq!(r.got(), ["doom stop"]);
        r.w.lost();
        r.w.connect();
        assert!(!r.state().doom && !r.state().presets.is_empty());
    }

    #[test]
    fn not_sent() {
        let mut old = rig_with(sim(DOOM_BUILD - 1));
        old.got();
        old.w.run_job(Job::Doom { path: file("doom-old", &wad(500)) });
        assert!(old.got().is_empty() && old.state().message.unwrap().text.contains("build 189"));
        let mut r = rig_with(sim(DOOM_BUILD));
        r.got();
        r.w.run_job(Job::Doom { path: file("doom-bad", b"nothing of the kind") });
        assert!(r.got().is_empty() && r.state().message.unwrap().text.starts_with("doom1.wad can't be used"));
    }

    #[test]
    fn jobs() {
        let j = |s: &str| serde_json::from_str::<Job>(s).unwrap();
        assert!(matches!(j(r#"{"type":"doom","path":"/x/doom1.wad"}"#), Job::Doom { path } if path == "/x/doom1.wad"));
        assert!(matches!(j(r#"{"type":"doomStop"}"#), Job::DoomStop));
    }
}
