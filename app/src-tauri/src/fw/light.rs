//! The Amp's fitted filters (build 73, USB): the Light data of a NAM model, made here ([`crate::fw_light`]) and
//! written into the last 4 KB of the model's slot.

use super::*;

impl Worker {
    /// Build 73, USB: can this pedal play Light data, and can it be read and written here?
    fn light_ready(&self) -> bool {
        self.data_ready(fw_light::LIGHT_BUILD, "").is_ok()
    }

    /// Which NAM slots have Light data for their model (`nam_light`): the slots not read yet, or whose name changed.
    pub(super) fn read_light(&mut self) -> Io<()> {
        if self.one_storage() && self.light_ready() {
            // (build 195 says it with the places)
            self.set(|s| s.nam_light = s.nam_at.iter().map(|p| p.map(|p| p.light_bytes > 0)).collect());
            return Ok(());
        }
        if !self.light_ready() {
            self.light_seen.clear();
            self.set(|s| s.nam_light.clear());
            return Ok(());
        }
        let names = self.slots_of(Kind::Nam);
        let mut light = self.state().nam_light.clone();
        light.resize(names.len(), None);
        self.light_seen.resize(names.len(), None);
        for (i, name) in names.iter().enumerate() {
            if name.is_none() || i >= fw_presets::SLOT_COUNT {
                light[i] = None;
                self.light_seen[i] = None;
            } else if self.light_seen[i] != *name || light[i].is_none() {
                light[i] = self.light_of(i)?;
                self.light_seen[i] = light[i].and(name.clone());
            }
        }
        self.set(|s| s.nam_light = light);
        Ok(())
    }

    /// NAM slot `i`: Light data for its model? None: empty, or it couldn't be read.
    fn light_of(&mut self, i: usize) -> Io<Option<bool>> {
        if self.one_storage() {
            self.read_places()?;
            return Ok(self.state().nam_at.get(i).copied().flatten().map(|p| p.light_bytes > 0));
        }
        let crc = match self.slot_header(Kind::Nam, i)? {
            Ok(Some(h)) => h.payload_crc,
            _ => return Ok(None),
        };
        let at = fw_presets::slot_offset(Kind::Nam, i) + fw_light::LIGHT_OFF;
        Ok(self.with_link(|l| l.flashread(at, fw_light::HEAD as u32))?.ok().map(|h| fw_light::has_light(&h, crc)))
    }

    /// Build 73, USB: make the Light data of NAM slot `which` (0-based), or of every used slot without it, here
    /// (fw_light.rs), and write each beside its model (the slot's last 4 KB); the pedal reloads the model and takes it.
    pub(super) fn make_light(&mut self, which: Option<usize>) -> Io<Outcome> {
        if let Err(e) = self.data_ready(fw_light::LIGHT_BUILD, "Making fitted filters") {
            return Ok(Some(Err(e)));
        }
        self.shared.cancel.store(false, Ordering::SeqCst);
        self.busy("Reading the slots".into());
        self.read_slots()?;
        let (names, light) = {
            let s = self.state();
            (s.nam_slots.clone(), s.nam_light.clone())
        };
        let todo: Vec<usize> = match which {
            Some(i) if names.get(i).is_some_and(Option::is_some) => vec![i],
            Some(i) => return Ok(Some(Err(format!("NAM slot {} is empty.", i + 1)))),
            None => (0..names.len()).filter(|&i| names[i].is_some() && light.get(i) == Some(&Some(false))).collect(),
        };
        if todo.is_empty() {
            return Ok(Some(Ok("Every saved model already has a fitted filter.".into())));
        }
        let total = todo.len();
        let (mut made, mut problems) = (Vec::new(), Vec::new());
        let mut stopped = false;
        for (k, &i) in todo.iter().enumerate() {
            if self.shared.cancel.load(Ordering::SeqCst) {
                stopped = true;
                break;
            }
            let name = names[i].clone().unwrap_or_default();
            match self.light_one(i, &name, k, total)? {
                Ok((null, secs)) => made.push((i, name, null, secs)),
                Err(Some(e)) => problems.push(format!("“{name}” (slot {}): {e}", i + 1)),
                Err(None) => {
                    stopped = true;
                    break;
                }
            }
        }
        if let Some(&(.., secs)) = made.last() {
            self.set(|s| s.light_secs = Some(secs.round() as u32));
        }
        if total == 1 {
            return Ok(Some(match (made.pop(), problems.pop()) {
                (Some((i, name, null, secs)), _) => Ok(format!(
                    "Saved a fitted filter for “{name}” in slot {} (made in {secs:.0} s). Its difference from the model on the test signal: {null:.1} dB (lower is closer).",
                    i + 1
                )),
                (None, Some(e)) => Err(format!("Couldn't make a fitted filter for {e}")),
                (None, None) => Err("Stopped: no fitted filter was made.".into()),
            }));
        }
        let mut text = format!("Made fitted filters for {} of {total} models", made.len());
        if !problems.is_empty() {
            text += &format!(", {} failed ({}{})", problems.len(), problems[0], if problems.len() > 1 { ", …" } else { "" });
        }
        text += if stopped { ". Stopped." } else { "." };
        Ok(Some(if made.is_empty() && !problems.is_empty() { Err(text) } else { Ok(text) }))
    }

    /// One slot's Light data, the `k`th of `total`: Ok((its null in dB, seconds)), Err(Some(why)) or Err(None) when
    /// stopped. The fit runs on its own thread while the link is kept up (status lines, the reads that are due).
    fn light_one(&mut self, i: usize, name: &str, k: usize, total: usize) -> Io<Result<(f64, f64), Option<String>>> {
        let show = |w: &mut Worker, what: &str, frac: f64| {
            let at = ((k as f64 + frac) / total as f64 * 1000.0).round() as usize;
            let text = if total == 1 {
                format!("{what} “{name}”: {}%", (frac * 100.0).round())
            } else {
                format!("{what} “{name}” ({} of {total})", k + 1)
            };
            w.show_progress(text, at, 1000, true);
        };
        show(self, "Reading", 0.0);
        let (h, img) = match self.slot_whole(Kind::Nam, i)? {
            Ok(Some(x)) => x,
            Ok(None) => return Ok(Err(Some("the slot is empty".into()))),
            Err(e) => return Ok(Err(Some(format!("reading the model failed: {e}")))),
        };
        if !self.one_storage() && fw_presets::SLOT_HDR + h.payload_len as usize > fw_light::LIGHT_OFF as usize {
            return Ok(Err(Some("the model is too large to leave room for a fitted filter in its slot".into())));
        }
        let payload = img[fw_presets::SLOT_HDR..].to_vec();
        let (tx, rx) = mpsc::channel();
        let (shared, opts) = (self.shared.clone(), self.light_opts.clone());
        let started = Instant::now();
        let job = std::thread::Builder::new()
            .name("light-fit".into())
            .spawn(move || fw_light::make(&payload, &opts, &mut |st| {
                let _ = tx.send(st);
            }, &shared.cancel));
        let job = match job {
            Ok(j) => j,
            Err(e) => return Ok(Err(Some(format!("couldn't start: {e}")))),
        };
        let mut shown: Option<Instant> = None;
        let mut frac = 0.0;
        while !job.is_finished() {
            self.poll(Duration::from_millis(40));
            if self.link.is_none() {
                self.shared.cancel.store(true, Ordering::SeqCst);
                let _ = job.join();
                return Err(std::io::Error::new(ErrorKind::BrokenPipe, "pedal disconnected"));
            }
            while let Ok(st) = rx.try_recv() {
                frac = match st {
                    fw_light::Stage::Native => 0.02,
                    fw_light::Stage::Fit { step, steps } => 0.02 + 0.95 * step as f64 / steps.max(1) as f64,
                    fw_light::Stage::Finish => 0.97,
                };
            }
            if shown.is_none_or(|t| t.elapsed() >= Duration::from_millis(250)) {
                show(self, "Making the fitted filter for", frac);
                shown = Some(Instant::now());
            }
        }
        let made = match job.join() {
            Ok(Ok(Some(m))) => m,
            Ok(Ok(None)) => return Ok(Err(None)),
            Ok(Err(e)) => return Ok(Err(Some(e))),
            Err(_) => return Ok(Err(Some("the fit failed".into()))),
        };
        let secs = started.elapsed().as_secs_f64();
        show(self, "Writing the fitted filter for", 0.99);
        let mut data = made.blob;
        let r = if self.one_storage() {
            self.with_link(|l| l.lightput(i + 1, &data))?
        } else {
            data.resize(fw_light::LIGHT_MAX, 0xFF);
            let at = fw_presets::slot_offset(Kind::Nam, i) + fw_light::LIGHT_OFF;
            self.with_link(|l| l.datawrite(at, &data))?
        };
        if matches!(&r, Err(e) if e == "lightput full") {
            self.no_room("filter", name, data.len());
            return Ok(Err(Some("there is no room left on the pedal. Delete a model, IR, effect or shell first".into())));
        }
        if let Err(e) = r {
            return Ok(Err(Some(format!("the pedal refused it: {e}"))));
        }
        let now = self.light_of(i)?;
        self.set(|s| {
            if let Some(x) = s.nam_light.get_mut(i) {
                *x = now;
            }
        });
        if let Some(seen) = self.light_seen.get_mut(i) {
            *seen = now.and(Some(name.to_string()));
        }
        Ok(if now == Some(true) { Ok((made.null_db, secs)) } else { Err(Some("it was written, but the slot doesn't show it when read back".into())) })
    }
}
