//! The looper's loop as a WAV file (firmware build 140, USB only): saving it (`loopread`) and loading one into the
//! pedal (`loopload`, `loopwrite`, `loopload done`), and its waveform (`loop wave`).

use super::*;
use open_stomp::ir::{Wav, resample};

/// The first build with the loop over USB.
pub const LOOP_WAV_BUILD: u32 = 140;
/// The looper's sample rate: one mono loop at 48 kHz.
const RATE: u32 = 48_000;
/// Samples per `loopread` (64 KB a reply) and per `loopwrite` (the pedal takes at most 32,704 bytes at a time).
const READ_SAMPLES: u32 = 32_768;
const WRITE_SAMPLES: usize = 16_000;
/// The shortest loop the pedal takes (looper.h LOOP_MIN) and, if it doesn't say, the longest (main.c LOOP_CAP).
const MIN_SAMPLES: usize = 4_800;
const CAP_SAMPLES: u32 = 0x63_7000;

/// `looplen <samples> <most> <state>` (the bare `loopread`).
fn parse_looplen(line: &str) -> Option<(u32, u32, String)> {
    let mut w = line.strip_prefix("looplen ")?.split_whitespace();
    Some((w.next()?.parse().ok()?, w.next()?.parse().ok()?, w.next()?.to_string()))
}

/// A 16-bit mono WAV at the looper's rate.
pub fn wav_bytes(samples: &[i16]) -> Vec<u8> {
    let data = samples.len() as u32 * 2;
    let mut b = Vec::with_capacity(44 + data as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes()); // PCM
    b.extend_from_slice(&1u16.to_le_bytes()); // mono
    b.extend_from_slice(&RATE.to_le_bytes());
    b.extend_from_slice(&(RATE * 2).to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data.to_le_bytes());
    for s in samples {
        b.extend_from_slice(&s.to_le_bytes());
    }
    b
}

/// A WAV file as the looper's samples: its channels mixed to mono, at 48 kHz, at most `cap` long (and whether it
/// was cut there).
pub fn loop_samples(bytes: &[u8], cap: usize) -> Result<(Vec<i16>, bool), String> {
    let wav = Wav::parse(bytes).map_err(|e| format!("can't read the WAV: {e:?}"))?;
    let ch = wav.channels.len().max(1) as f32;
    let n = wav.channels.iter().map(Vec::len).min().unwrap_or(0);
    let mono: Vec<f32> = (0..n).map(|i| wav.channels.iter().map(|c| c[i]).sum::<f32>() / ch).collect();
    // (before resampling, a little more than the most it can hold: resampling all of a long file takes a while)
    let keep = ((cap as u64 + 64) * wav.sample_rate as u64 / RATE as u64) as usize;
    let mono = if mono.len() > keep { &mono[..keep] } else { &mono[..] };
    let mut x = resample(mono, wav.sample_rate, RATE);
    let cut = x.len() > cap;
    x.truncate(cap);
    if x.len() < MIN_SAMPLES {
        return Err("it is too short: a loop is at least 0.1 seconds".into());
    }
    Ok((x.iter().map(|v| (v * 32768.0).round().clamp(-32768.0, 32767.0) as i16).collect(), cut))
}

impl Worker {
    /// The loop's length and the most it can hold (samples) and the looper's state; build 140 before the bare
    /// `loopread` answered: from the status line.
    fn loop_len(&mut self) -> Io<(u32, u32, String)> {
        let r = self.with_link(|l| l.line("loopread", parse_looplen))?;
        Ok(r.unwrap_or_else(|| {
            let s = self.shared.status.lock().unwrap();
            let ms: u32 = s.fields.get("loop_len_ms").and_then(|v| v.parse().ok()).unwrap_or(0);
            (ms * (RATE / 1000), CAP_SAMPLES, s.fields.get("loop").cloned().unwrap_or_default())
        }))
    }

    /// Save the loop as it plays now (the version undo has reached) to `path`.
    pub(super) fn loop_save(&mut self, path: &str) -> Io<Outcome> {
        if let Err(e) = self.data_ready(LOOP_WAV_BUILD, "Saving the loop") {
            return Ok(Some(Err(e)));
        }
        let (len, _, state) = self.loop_len()?;
        if state == "empty" || state == "arm" || len == 0 {
            return Ok(Some(Err("The looper has no loop to save.".into())));
        }
        if state == "rec" {
            return Ok(Some(Err("The looper is recording: save the loop once it plays.".into())));
        }
        let mut samples: Vec<i16> = Vec::with_capacity(len as usize);
        let total = len.div_ceil(READ_SAMPLES) as usize;
        for (k, (at, n)) in (0..len).step_by(READ_SAMPLES as usize).map(|at| (at, READ_SAMPLES.min(len - at))).enumerate() {
            if self.shared.cancel.load(Ordering::SeqCst) {
                return Ok(Some(Err("Saving the loop cancelled; nothing was saved.".into())));
            }
            self.show_progress(format!("Reading the loop: {}%", k * 100 / total), k, total, true);
            let head = format!("loopread {at} {n} ");
            let lines = self.with_link(|l| l.command(&format!("loopread {at} {n}"), Duration::from_secs(10), |l| l.starts_with("loopread ") || proto::is_reply_end(l)))?;
            let Some(l) = lines.last() else { return Ok(Some(Err("The pedal didn't answer while the loop was read.".into()))) };
            let Some(b) = l.strip_prefix(head.as_str()) else { return Ok(Some(Err(format!("Reading the loop failed: {}", complaint(l))))) };
            match B64.decode(b.trim()) {
                Ok(d) if d.len() == 2 * n as usize => samples.extend(d.as_chunks::<2>().0.iter().map(|c| i16::from_le_bytes(*c))),
                _ => return Ok(Some(Err("A piece of the loop came damaged; nothing was saved. Try again.".into()))),
            }
        }
        if let Err(e) = std::fs::write(path, wav_bytes(&samples)) {
            return Ok(Some(Err(format!("Couldn't write {path}: {e}"))));
        }
        let name = Path::new(path).file_name().map_or(path.into(), |n| n.to_string_lossy().into_owned());
        Ok(Some(Ok(format!("Saved the loop ({:.1} s) as {name}.", len as f64 / RATE as f64))))
    }

    /// Load a WAV file as the loop: what the looper holds now is replaced; the new loop waits, stopped.
    pub(super) fn loop_load(&mut self, path: &str) -> Io<Outcome> {
        if let Err(e) = self.data_ready(LOOP_WAV_BUILD, "Loading a loop") {
            return Ok(Some(Err(e)));
        }
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) => return Ok(Some(Err(format!("Couldn't read {path}: {e}")))),
        };
        let (_, cap, _) = self.loop_len()?;
        self.busy("Preparing the loop".into());
        let (samples, cut) = match loop_samples(&bytes, cap as usize) {
            Ok(s) => s,
            Err(e) => return Ok(Some(Err(format!("Couldn't load it as a loop: {e}")))),
        };
        match self.with_link(|l| l.ask(&format!("loopload {}", samples.len()), Duration::from_secs(2)))? {
            Ok(_) => {}
            Err(e) => return Ok(Some(Err(format!("The looper didn't take it: {e}")))),
        }
        let total = samples.len().div_ceil(WRITE_SAMPLES);
        for (k, chunk) in samples.chunks(WRITE_SAMPLES).enumerate() {
            if self.shared.cancel.load(Ordering::SeqCst) {
                return Ok(Some(Err("Loading the loop cancelled; the looper is empty.".into())));
            }
            self.show_progress(format!("Sending the loop: {}%", k * 100 / total), k, total, true);
            let data: Vec<u8> = chunk.iter().flat_map(|s| s.to_le_bytes()).collect();
            let at = (k * WRITE_SAMPLES) as u32;
            let mut r = self.with_link(|l| l.send_file("loopwrite", Some(at), &data, ""))?;
            if matches!(&r, Err(e) if e.ends_with("crc")) {
                r = self.with_link(|l| l.send_file("loopwrite", Some(at), &data, ""))?; // (a hiccup on the cable)
            }
            if let Err(e) = r {
                return Ok(Some(Err(format!("Sending the loop failed: {e}. The looper is empty."))));
            }
        }
        match self.with_link(|l| l.ask("loopload done", Duration::from_secs(2)))? {
            Ok(_) => {}
            Err(e) => return Ok(Some(Err(format!("The looper didn't take the loop: {e}")))),
        }
        self.last_wave = None;
        let secs = samples.len() as f64 / RATE as f64;
        Ok(Some(Ok(if cut {
            format!("Loaded the first {secs:.1} s (the most the looper holds); it is stopped: press Play.")
        } else {
            format!("Loaded the loop ({secs:.1} s); it is stopped: press Play.")
        })))
    }

    /// The waveform, again when the status line's `loop_wave=` has moved on (at most every 0.3 s; 2 s over Bluetooth).
    pub(super) fn loop_wave_due(&mut self) -> Io<()> {
        let (wave, state) = {
            let s = self.shared.status.lock().unwrap();
            (s.fields.get("loop_wave").cloned(), s.fields.get("loop").cloned())
        };
        let Some(wave) = wave else { return Ok(()) };
        if self.last_wave.as_deref() == Some(wave.as_str()) {
            return Ok(());
        }
        let every = if self.bluetooth() { Duration::from_secs(2) } else { Duration::from_millis(300) };
        if self.last_wave.is_some() && self.wave_at.elapsed() < every {
            return Ok(());
        }
        self.wave_at = Instant::now();
        self.last_wave = Some(wave);
        let peaks = if matches!(state.as_deref(), Some("empty" | "arm" | "rec")) {
            Vec::new()
        } else {
            self.with_link(|l| l.line("loop wave", proto::parse_loop_wave))?.unwrap_or_default()
        };
        if self.state().loop_wave != peaks {
            self.set(|s| s.loop_wave = peaks);
            self.emit();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_loop_loads_back_the_same() {
        let x: Vec<i16> = (0..9000).map(|i| ((i * 37) % 20000 - 10000) as i16).collect();
        let (y, cut) = loop_samples(&wav_bytes(&x), CAP_SAMPLES as usize).unwrap();
        assert!(!cut);
        assert_eq!(x, y);
    }

    #[test]
    fn a_file_is_mixed_to_mono_cut_to_fit_and_refused_when_too_short() {
        // 2 channels, 44.1 kHz, 1 s: one channel full scale-ish, the other silent: half of it
        let n = 44_100;
        let mut b = wav_bytes(&[]);
        let data: Vec<u8> = (0..n).flat_map(|_| [8000i16.to_le_bytes(), 0i16.to_le_bytes()].concat()).collect();
        b[22] = 2; // channels
        b[24..28].copy_from_slice(&44_100u32.to_le_bytes());
        b[28..32].copy_from_slice(&(44_100u32 * 4).to_le_bytes());
        b[32] = 4;
        b[40..44].copy_from_slice(&(data.len() as u32).to_le_bytes());
        b[4..8].copy_from_slice(&(36 + data.len() as u32).to_le_bytes());
        b.extend_from_slice(&data);
        let (y, cut) = loop_samples(&b, 30_000).unwrap();
        assert!(cut);
        assert_eq!(y.len(), 30_000);
        assert!(y[1000..29_000].iter().all(|&v| (v - 4000).abs() <= 2), "{:?}", &y[1000..1010]);
        assert!(loop_samples(&wav_bytes(&[0; 1000]), 30_000).is_err());
        assert_eq!(parse_looplen("looplen 20000 6516736 stop"), Some((20000, 6516736, "stop".into())));
        assert_eq!(proto::parse_loop_wave("loopwave 00ff40"), Some(vec![0, 255, 64]));
    }
}
