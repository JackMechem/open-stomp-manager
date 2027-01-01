//! The serial link to a pedal running the Open Stomp firmware (USB, or Bluetooth through [`crate::fw_ble`]): finding
//! and opening its port, reading lines and the status line, sending commands and files.

use super::*;

/// Open a pedal's USB serial port. The errors that the app explains are kept apart: PermissionDenied (on Linux, the
/// udev rules are missing and the Manager can add them) and ResourceBusy (another program, most likely another
/// Manager, has the port open: issue #52).
pub(super) fn open_usb(path: &str) -> Io<Box<dyn Port>> {
    serialport::new(path, 115_200)
        .timeout(Duration::from_millis(20))
        .open()
        .map(|mut p| {
            // the firmware only sends while DTR is up (TinyUSB tud_cdc_connected, usb_board.c): Linux raises it on
            // open, Windows doesn't, so the pedal would hear us but never answer
            let _ = p.write_data_terminal_ready(true);
            let _ = p.write_request_to_send(true);
            Box::new(p) as Box<dyn Port>
        })
        .map_err(|e| match e.kind {
            serialport::ErrorKind::Io(k) => std::io::Error::new(k, e.description),
            // (EBUSY)
            serialport::ErrorKind::NoDevice => std::io::Error::new(ErrorKind::ResourceBusy, e.description),
            _ => std::io::Error::other(e),
        })
}

/// The serial port of a pedal running the custom firmware, if one is plugged in. `STOMP_FIRMWARE_PORT=<path>` (debug
/// builds) uses that port instead: the firmware's `tools/pedal_pty.py` runs the firmware in an emulator behind one.
pub(super) fn find_port() -> Option<String> {
    if cfg!(debug_assertions)
        && let Ok(path) = std::env::var("STOMP_FIRMWARE_PORT")
    {
        return std::path::Path::new(&path).exists().then_some(path);
    }
    #[cfg(target_os = "linux")]
    {
        // sysfs: works without libudev
        let mut ttys: Vec<_> = std::fs::read_dir("/sys/class/tty").ok()?.flatten().map(|e| e.file_name()).collect();
        ttys.sort();
        for t in ttys {
            let t = t.to_string_lossy().into_owned();
            if !t.starts_with("ttyACM") {
                continue;
            }
            let Ok(dev) = std::fs::canonicalize(format!("/sys/class/tty/{t}/device")) else { continue };
            let Some(usb) = dev.parent() else { continue };
            let id = |f: &str| std::fs::read_to_string(usb.join(f)).ok().and_then(|s| u16::from_str_radix(s.trim(), 16).ok());
            if matches!((id("idVendor"), id("idProduct")), (Some(v), Some(p)) if IDS.contains(&(v, p))) {
                return Some(format!("/dev/{t}"));
            }
        }
        None
    }
    #[cfg(not(target_os = "linux"))]
    {
        serialport::available_ports().ok()?.into_iter().find_map(|p| match p.port_type {
            serialport::SerialPortType::UsbPort(u) if IDS.contains(&(u.vid, u.pid)) => Some(p.port_name),
            _ => None,
        })
    }
}

/// Over Bluetooth: how long a reply may pause between its lines.
const STILL_COMING: Duration = Duration::from_secs(5);
/// How long to wait for the answer that ends the old replies ([`Link::resync`]).
const SYNC_WAIT: Duration = Duration::from_secs(20);

pub(super) struct Link {
    port: Box<dyn Port>,
    /// Bluetooth: replies take longer (see [`Link::patience`]).
    pub(super) slow: bool,
    buf: Vec<u8>,
    /// The latest status line, with the values sent since then.
    pub(super) status: BTreeMap<String, String>,
    /// A status line (or a sent value) not yet passed on.
    pub(super) fresh: bool,
    /// When the last command went, for the activity log's reply times (#84).
    sent_at: Option<Instant>,
    /// What changed from one status line to the next, for the activity log.
    tracker: fw_log::Tracker,
    /// Bluetooth: a reply may still be on its way (one that didn't come in time, or an earlier connection's), and would
    /// pass for the next command's: see [`Link::resync`].
    pub(super) behind: bool,
    syncs: u32,
}

/// A line for the activity log: at most `n` characters, with its length when cut.
fn clip(line: &str, n: usize) -> String {
    if line.chars().count() <= n {
        return line.to_string();
    }
    let s: String = line.chars().take(n).collect();
    format!("{s}… ({} bytes)", line.len())
}

/// The activity log: about the Bluetooth link (#84).
fn note(text: String) {
    fw_log::push(Entry::new(Topic::Bluetooth, text, ""));
}

/// Most of a reply's text that is kept in the log.
const REPLY_KEPT: usize = 4000;

impl Link {
    pub(super) fn new(port: Box<dyn Port>, transport: Transport) -> Link {
        Link {
            port,
            slow: transport == Transport::Bluetooth,
            buf: Vec::new(),
            status: BTreeMap::new(),
            fresh: false,
            sent_at: None,
            tracker: fw_log::Tracker::default(),
            behind: transport == Transport::Bluetooth,
            syncs: 0,
        }
    }

    /// A reply's wait as USB needs it, made longer over Bluetooth: the module delivers only ~1.5 KB/s from the pedal
    /// (v49 paces its serial link to the module at that; faster, the module dropped bytes), shared with the status
    /// line. A `presets` list is ~1.5 KB (1 s), `slots` up to ~5 KB (3.5 s), `settings` ~2 KB: the lists' 4 s become
    /// 12 s, a one-line reply's 2 s 8 s.
    pub(super) fn patience(&self, usb: Duration) -> Duration {
        if self.slow { usb * 2 + Duration::from_secs(4) } else { usb }
    }

    /// Lines other than status lines, for up to `wait`, stopping after one that `done` accepts.
    pub(super) fn read(&mut self, wait: Duration, mut done: impl FnMut(&str) -> bool) -> Io<Vec<String>> {
        let mut end = Instant::now() + wait;
        let mut out = Vec::new();
        let mut tmp = [0u8; 4096];
        loop {
            while let Some(i) = self.buf.iter().position(|&b| b == b'\n') {
                let line = String::from_utf8_lossy(&self.buf[..i]).trim_end_matches('\r').to_string();
                self.buf.drain(..=i);
                fw_log::line(false, &line);
                // (build 40 on, after `events on`: a change, said at once, also in the middle of a reply)
                if line.starts_with("ev ") {
                    self.tracker.event(&line).into_iter().for_each(fw_log::push);
                    continue;
                }
                if let Some(s) = proto::parse_status(&line) {
                    // over Bluetooth (v49) a line has only what changed since the last one (all of it now and then;
                    // build 131: marked full=1, and it replaces what we have, so fields that went away go)
                    let mut s = s;
                    if self.slow && s.remove("full").is_none() {
                        self.status.extend(s);
                    } else {
                        self.status = s;
                    }
                    self.fresh = true;
                    self.tracker.status(&self.status, Instant::now()).into_iter().for_each(fw_log::push);
                    continue;
                }
                if line.trim().is_empty() {
                    continue;
                }
                let stop = done(&line);
                out.push(line);
                if stop {
                    self.replied(&out);
                    return Ok(out);
                }
                if self.slow && wait >= Duration::from_secs(1) {
                    // (a list still coming: slow isn't lost)
                    end = end.max(Instant::now() + STILL_COMING);
                }
            }
            if Instant::now() >= end {
                self.replied(&out);
                return Ok(out);
            }
            match self.port.read(&mut tmp) {
                Ok(0) => return Err(std::io::Error::new(ErrorKind::BrokenPipe, "pedal disconnected")),
                Ok(n) => self.buf.extend_from_slice(&tmp[..n]),
                Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::Interrupted | ErrorKind::WouldBlock) => {}
                Err(e) => return Err(e),
            }
        }
    }

    /// Write everything, waiting while the pedal is busy: the port's timeout (20 ms, for reads) also applies
    /// to writes, and a long batch or an upload can take longer than that to be taken.
    pub(super) fn write(&mut self, data: &[u8]) -> Io<()> {
        let end = Instant::now() + Duration::from_secs(5);
        let mut at = 0;
        while at < data.len() {
            match self.port.write(&data[at..]) {
                Ok(0) => return Err(std::io::Error::new(ErrorKind::WriteZero, "pedal disconnected")),
                Ok(n) => at += n,
                Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::Interrupted | ErrorKind::WouldBlock) && Instant::now() < end => {}
                Err(e) => return Err(e),
            }
        }
        self.port.flush()
    }

    fn write_line(&mut self, text: &str) -> Io<()> {
        self.sent(text);
        self.write(format!("{text}\n").as_bytes())
    }

    /// Commands going out, for the activity log.
    pub(super) fn sent(&mut self, text: &str) {
        for l in text.lines().filter(|l| !l.trim().is_empty()) {
            fw_log::line(true, l);
            fw_log::push(Entry { host: true, raw: clip(l, REPLY_KEPT), ..Entry::new(Topic::Commands, clip(l, 100), "") });
        }
        self.sent_at = Some(Instant::now());
    }

    /// What the pedal answered: one row, a list with how many lines it has; its text is the row's raw text.
    fn replied(&mut self, lines: &[String]) {
        let Some(last) = lines.last() else { return };
        let mut about = Vec::new();
        if lines.len() > 1 {
            about.push(format!("{} lines", lines.len()));
        }
        if let Some(t) = self.sent_at.take() {
            about.push(format!("{} ms", t.elapsed().as_millis()));
        }
        let mut raw = String::new();
        for l in lines {
            // (`flashread`, `fb`: kilobytes of data that say nothing here)
            raw += &clip(l, 1000);
            raw.push('\n');
            if raw.len() > REPLY_KEPT {
                raw += "…";
                break;
            }
        }
        fw_log::push(Entry { raw: raw.trim_end().into(), ..Entry::new(Topic::Commands, clip(last, 100), about.join(", ")) });
        if last.starts_with("err") {
            fw_log::push(Entry::new(Topic::System, "The pedal refused", clip(last, 200)));
        }
    }

    pub(super) fn command(&mut self, text: &str, wait: Duration, done: impl FnMut(&str) -> bool) -> Io<Vec<String>> {
        // a late reply to an earlier command must not pass for this one's
        self.read(Duration::ZERO, |_| false)?;
        if self.behind {
            self.resync()?;
        }
        self.write_line(text)?;
        let wait = self.patience(wait);
        let mut done = done;
        let mut ended = false;
        let lines = self.read(wait, |l| {
            ended = done(l);
            ended
        })?;
        if !ended {
            self.behind |= self.slow;
            note(format!("no {}reply to “{}” in {:.1} s", if lines.is_empty() { "" } else { "whole " }, clip(text, 60), wait.as_secs_f32()));
        }
        Ok(lines)
    }

    /// Bluetooth: get back in step after a reply that didn't come in time. It can still come, was then taken for the
    /// next command's, and every reply after it was one behind (the presets for the slots, and an empty preset list).
    /// The pedal answers a command it doesn't know with `? <command>`: whatever comes before that is old.
    pub(super) fn resync(&mut self) -> Io<()> {
        self.syncs += 1;
        let mark = format!("sync {}", self.syncs);
        let answer = format!("? {mark}");
        self.write_line(&mark)?;
        let mut seen = false;
        self.read(SYNC_WAIT, |l| {
            seen = l == answer;
            seen
        })?;
        self.behind = !seen;
        if !seen {
            note(format!("no answer to “{mark}” in {} s", SYNC_WAIT.as_secs()));
        }
        Ok(())
    }

    /// Bluetooth: ready for a file again after one that failed. `waiting`: the pedal may still be waiting for bytes; it
    /// gives up after 3 s without any. What came after it gave up was read as a command line, maybe one without an end:
    /// that is ended here, or it would be the start of the next command.
    pub(super) fn start_over(&mut self, waiting: bool) -> Io<()> {
        if waiting {
            self.read(Duration::from_secs(4), |l| l.starts_with("err"))?;
        }
        self.write(b"\n")?;
        self.resync()
    }

    /// A one-line command: Ok(its `ok` line), or Err(the pedal's complaint).
    pub(super) fn ask(&mut self, text: &str, wait: Duration) -> Io<Result<String, String>> {
        let lines = self.command(text, wait, proto::is_reply_end)?;
        Ok(match lines.last() {
            Some(l) if l.starts_with("ok") => Ok(l.clone()),
            Some(l) if proto::is_reply_end(l) => Err(complaint(l)),
            _ => Err(format!("the pedal didn't answer “{}”", text.split(' ').next().unwrap_or(text))),
        })
    }

    /// Send a slot image to the pedal's RAM: Ok(the name it took) or Err(its complaint).
    pub(super) fn upload(&mut self, image: &[u8]) -> Io<Result<String, String>> {
        self.send_file("upload", None, image, "")
    }

    /// Build 139: `upload <len> <crc32> keep`: the Amp / Cab keep the model or IR they play.
    pub(super) fn upload_keep(&mut self, image: &[u8]) -> Io<Result<String, String>> {
        self.send_file("upload", None, image, " keep")
    }

    /// `<cmd> [<offset>] <len> <crc32>`, `ready`, then the bytes (`upload`, build 67 `datawrite <offset>`, build 77
    /// `fxput`): Ok(the text after `ok <cmd>`) or Err(the pedal's complaint).
    pub(super) fn send_file(&mut self, cmd: &str, offset: Option<u32>, image: &[u8], tail: &str) -> Io<Result<String, String>> {
        let crc = fw_convert::crc32(image);
        let at = offset.map_or(String::new(), |o| format!(" {o}"));
        let lines = self.command(&format!("{cmd}{at} {} {crc}{tail}", image.len()), Duration::from_secs(2), |l| l.starts_with("ready") || proto::is_reply_end(l))?;
        match lines.last() {
            Some(l) if l.starts_with("ready") => {}
            Some(l) => return Ok(Err(complaint(l))),
            None => return Ok(Err(format!("the pedal didn't answer “{cmd}”"))),
        }
        // (Bluetooth: whole tunnel frames)
        for chunk in image.chunks(if self.slow { 4 * fw_ble::FRAME_RAW } else { 512 }) {
            self.write(chunk)?;
        }
        // over Bluetooth the writes are paced by the pedal's credits, so at most a window (1 KB) is still in flight
        // here, a tenth of a second of the module's 115200-baud link into the pedal; the reply is one short line out.
        // Still, allow for the whole image at a quarter of that rate (100 KB: 33 s), in case credits ran ahead
        let wait = if self.slow { Duration::from_secs(8) + Duration::from_millis(image.len() as u64 / 3) } else { Duration::from_secs(8) };
        let ok = format!("ok {cmd}");
        let lines = self.read(wait, |l| l.starts_with(&ok) || l.starts_with("err"))?;
        self.behind |= self.slow && !lines.last().is_some_and(|l| l.starts_with(&ok) || l.starts_with("err"));
        Ok(match lines.last() {
            Some(l) if l.starts_with(&ok) => Ok(l[ok.len()..].trim().to_string()),
            Some(l) => Err(complaint(l)),
            None => Err(format!("no reply after the {}", match cmd {
                "upload" => "upload",
                "datawrite" => "block",
                _ => "file",
            })),
        })
    }

    /// `flashread <offset> <len>` (build 66, USB): exactly `len` bytes, or why not.
    pub(super) fn flashread(&mut self, offset: u32, len: u32) -> Io<Result<Vec<u8>, String>> {
        let head = format!("flashread {offset} {len} ");
        let lines = self.command(&format!("flashread {offset} {len}"), Duration::from_secs(10), |l| l.starts_with("flashread ") || proto::is_reply_end(l))?;
        let Some(l) = lines.last() else { return Ok(Err("the pedal didn't answer".into())) };
        let Some(b) = l.strip_prefix(head.as_str()) else { return Ok(Err(complaint(l))) };
        Ok(match B64.decode(b.trim()) {
            Ok(d) if d.len() == len as usize => Ok(d),
            Ok(d) => Err(format!("{} bytes came instead of {len}", d.len())),
            Err(_) => Err("the reply was damaged".into()),
        })
    }

    /// `flashcrc <offset> <len>` (build 66): the pedal's CRC-32 of that flash, or None.
    pub(super) fn flashcrc(&mut self, offset: u32, len: u32) -> Io<Option<u32>> {
        self.line(&format!("flashcrc {offset} {len}"), |t| crate::install::parse_flashcrc(t, offset, len))
    }

    /// `datawrite`, sent once more if the bytes arrived damaged (the pedal's CRC didn't match): a hiccup on the cable,
    /// not a refusal.
    pub(super) fn datawrite(&mut self, offset: u32, data: &[u8]) -> Io<Result<(), String>> {
        let r = self.datawrite_once(offset, data)?;
        if matches!(&r, Err(e) if e.ends_with("crc")) {
            return self.datawrite_once(offset, data);
        }
        Ok(r)
    }

    /// Build 195: `lightput <slot> <len> <crc32>`, then a fitted filter's bytes; once more if they arrived damaged.
    pub(super) fn lightput(&mut self, slot: usize, data: &[u8]) -> Io<Result<(), String>> {
        let mut r = self.send_file("lightput", Some(slot as u32), data, "")?;
        if matches!(&r, Err(e) if e.ends_with("crc")) {
            r = self.send_file("lightput", Some(slot as u32), data, "")?;
        }
        Ok(r.map(|_| ()))
    }

    /// `datawrite <offset> <len> <crc32>`, then the bytes (build 67, USB only).
    fn datawrite_once(&mut self, offset: u32, data: &[u8]) -> Io<Result<(), String>> {
        Ok(self.send_file("datawrite", Some(offset), data, "")?.map(|_| ()))
    }

    /// A numbered list: `count` entries, or as many as the pedal lists (None: `slots`, 50 or 100 by version, build 199 as many as are used).
    pub(super) fn numbered(&mut self, text: &str, count: Option<usize>) -> Io<Result<Vec<Option<String>>, String>> {
        // (its own `ok`: another command's isn't the end of this list)
        let ok = format!("ok {}", text.split(' ').next().unwrap_or(text));
        let lines = self.command(text, Duration::from_secs(4), |l| l.starts_with(&ok) || l.starts_with("err"))?;
        Ok(match lines.last() {
            Some(l) if count.is_none() && l.starts_with(&format!("{ok} used=")) => {
                let used = l.rsplit('=').next().and_then(|n| n.parse().ok());
                used.and_then(|n| proto::parse_slots(&lines, n)).ok_or_else(|| format!("part of the reply to “{text}” is missing"))
            }
            Some(l) if l.starts_with(&ok) => match count.or_else(|| proto::numbered_to(&lines)) {
                Some(n) if proto::has_all(&lines, n) => Ok(proto::parse_numbered(&lines, n)),
                _ => Err(format!("part of the reply to “{text}” is missing")),
            },
            Some(l) if l.starts_with("err") => Err(complaint(l)),
            _ => Err(format!("the pedal didn't answer “{text}”")),
        })
    }

    /// A command whose reply is one line of its own form (`settings`, `themes`, `theme_colors`, `help`).
    pub(super) fn line<T>(&mut self, text: &str, parse: impl Fn(&str) -> Option<T>) -> Io<Option<T>> {
        let lines = self.command(text, Duration::from_secs(2), |l| parse(l).is_some() || proto::is_reply_end(l))?;
        Ok(lines.last().and_then(|l| parse(l)))
    }
}

/// `err preset -3` → `preset -3`; `? frob` → a sentence.
pub(super) fn complaint(line: &str) -> String {
    if let Some(c) = line.strip_prefix("? ") {
        return format!("the pedal doesn't know “{c}” (older firmware?)");
    }
    line.trim_start_matches("err").trim().to_string()
}
