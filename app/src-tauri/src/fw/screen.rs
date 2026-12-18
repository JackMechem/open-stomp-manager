//! Screen mirroring (firmware build 64: `fbsum`, `fb`): the pedal's framebuffer, read in bands that changed, and
//! turned into a PNG for the frontend.

use super::*;

/// The pedal's framebuffer: RGB565 little-endian, 320 x 240, read in bands of 8 rows.
pub const SCREEN_W: usize = 320;
pub const SCREEN_H: usize = 240;
const SCREEN_BAND: usize = 8;
const SCREEN_BANDS: usize = SCREEN_H / SCREEN_BAND;
pub(super) const SCREEN_BAND_BYTES: usize = SCREEN_W * SCREEN_BAND * 2;

/// How often the band checksums are asked for while the screen view is open.
pub(super) const SCREEN_EVERY: Duration = Duration::from_millis(70);

pub struct Screen {
    pub frame: Vec<u8>,
    pub seq: u64,
}

/// The mirrored screen as a PNG (8-bit RGB, deflate's stored blocks: no compression library needed; ~230 KB).
pub fn screen_png(rgb565: &[u8]) -> Vec<u8> {
    let mut raw = Vec::with_capacity(SCREEN_H * (1 + SCREEN_W * 3));
    for row in rgb565.as_chunks::<{ SCREEN_W * 2 }>().0.iter().take(SCREEN_H) {
        raw.push(0);
        for px in row.as_chunks::<2>().0 {
            let p = u16::from_le_bytes(*px);
            let (r, g, b) = ((p >> 11) as u8, (p >> 5 & 63) as u8, (p & 31) as u8);
            raw.extend_from_slice(&[r << 3 | r >> 2, g << 2 | g >> 4, b << 3 | b >> 2]);
        }
    }
    let mut z = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = raw.chunks(65535).collect();
    for (i, blk) in blocks.iter().enumerate() {
        z.push(u8::from(i + 1 == blocks.len()));
        let n = blk.len() as u16;
        z.extend_from_slice(&n.to_le_bytes());
        z.extend_from_slice(&(!n).to_le_bytes());
        z.extend_from_slice(blk);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &raw {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    z.extend_from_slice(&(b << 16 | a).to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |kind: &[u8], data: &[u8]| {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut body = kind.to_vec();
        body.extend_from_slice(data);
        out.extend_from_slice(&body);
        out.extend_from_slice(&fw_convert::crc32(&body).to_be_bytes());
    };
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&(SCREEN_W as u32).to_be_bytes());
    ihdr.extend_from_slice(&(SCREEN_H as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(b"IHDR", &ihdr);
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    out
}

/// Ascending numbers as runs of consecutive ones: (first, how many). The screen's changed bands, read a run at a time.
fn runs(sorted: &[usize]) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    for &b in sorted {
        match out.last_mut() {
            Some((b0, n)) if *b0 + *n == b => *n += 1,
            _ => out.push((b, 1)),
        }
    }
    out
}

impl Worker {
    /// One round of screen mirroring: the band checksums, then the bands that changed, in runs.
    pub(super) fn mirror(&mut self) -> Io<()> {
        if self.bluetooth() {
            return self.screen_off("The screen can be shown over USB only.");
        }
        let lines = self.with_link(|l| l.command("fbsum", Duration::from_secs(2), |x| x.starts_with("fbsum") || proto::is_reply_end(x)))?;
        let sums: Vec<String> = match lines.last() {
            Some(l) if l == "fbsum off" => return self.screen_off("The pedal can't share its screen right now. Restart it and try again."),
            Some(l) if l == "fbsum disabled" => return self.screen_paused(),
            Some(l) if l.starts_with("fbsum ") => l.split_whitespace().skip(1).map(str::to_string).collect(),
            Some(l) if l.starts_with('?') => return self.screen_off("This version of the Open Stomp firmware can't share its screen: update it to show the screen here."),
            _ => return Ok(()),                       // (no answer this time: try again)
        };
        if sums.len() != SCREEN_BANDS {
            return self.screen_off("The pedal's screen couldn't be read. Reconnect it and try again.");
        }
        if self.screen_ok != Some(true) {
            self.screen_ok = Some(true);
            self.set(|s| {
                s.screen_note = None;
                s.screen_disabled = false;
            });
            self.emit();
        }
        let changed: Vec<usize> = (0..SCREEN_BANDS).filter(|&i| self.screen_sums.get(i) != Some(&sums[i])).collect();
        if changed.is_empty() {
            return Ok(());
        }
        let mut got: Vec<(usize, Vec<u8>)> = Vec::new();
        for (b0, n) in runs(&changed) {
            let head = format!("fb {b0} {n} ");
            let lines = self.with_link(|l| l.command(&format!("fb {b0} {n}"), Duration::from_secs(3), |x| x.starts_with("fb ") || proto::is_reply_end(x)))?;
            let data = lines.last().and_then(|l| l.strip_prefix(head.as_str())).and_then(|b| B64.decode(b.trim()).ok());
            match data {
                Some(d) if d.len() == n * SCREEN_BAND_BYTES => got.push((b0, d)),
                _ => return Ok(()),                   // (a garbled reply: the checksums aren't kept, so next time again)
            }
        }
        let seq = {
            let mut sc = self.shared.screen.lock().unwrap();
            for (b0, d) in got {
                sc.frame[b0 * SCREEN_BAND_BYTES..b0 * SCREEN_BAND_BYTES + d.len()].copy_from_slice(&d);
            }
            sc.seq += 1;
            sc.seq
        };
        self.screen_sums = sums;
        (self.sink)(Event::Screen(seq));
        Ok(())
    }

    /// Screen sharing is off on the pedal: say so, and look again about once a second (it may be turned on there).
    fn screen_paused(&mut self) -> Io<()> {
        self.screen_ok = None;
        self.screen_sums.clear();
        self.screen_at = Instant::now() + Duration::from_millis(900);
        if !self.state().screen_disabled {
            self.set(|s| {
                s.screen_disabled = true;
                s.screen_note = Some("To see the pedal's screen here, turn on Screen sharing (on the pedal: Settings › USB and Bluetooth).".into());
            });
            self.emit();
        }
        Ok(())
    }

    fn screen_off(&mut self, why: &str) -> Io<()> {
        self.screen_ok = Some(false);
        self.set(|s| s.screen_note = Some(why.to_string()));
        self.emit();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn changed_bands_are_read_in_runs() {
        assert_eq!(super::runs(&[]), vec![]);
        assert_eq!(super::runs(&[3]), vec![(3, 1)]);
        assert_eq!(super::runs(&[0, 1, 2, 5, 7, 8]), vec![(0, 3), (5, 1), (7, 2)]);
    }
}
