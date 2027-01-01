//! The jobs that read and write the pedal's flash directly (`flashread`, `flashcrc`, `datawrite`; build 66 on, USB
//! only): data backups ([`crate::fw_data`]), preset export and import ([`crate::fw_presets`]).

use super::*;

/// A slot's header and its whole image.
type SlotWhole = (SlotHeader, Vec<u8>);

/// An export's slots, each read once: (kind code, slot) -> its file in the export and its header, or why it isn't
/// included.
type ExportSlots = BTreeMap<(u32, usize), Result<(String, SlotHeader), String>>;

/// `len` bytes in pieces of `size` (the last one shorter): (offset, length).
fn pieces(len: u32, size: u32) -> impl Iterator<Item = (u32, u32)> {
    (0..len).step_by(size as usize).map(move |at| (at, size.min(len - at)))
}

impl Worker {
    /// The pedal can do this data job: connected over USB with firmware `build` or later.
    pub(super) fn data_ready(&self, build: u32, what: &str) -> Result<(), String> {
        if self.bluetooth() {
            return Err(format!("{what} needs the USB cable: it isn't possible over Bluetooth."));
        }
        let v = self.state().version.clone();
        match v.as_deref().map(fw_data::parse_version) {
            Some((Some(b), _)) if b >= build => Ok(()),
            _ => Err(format!(
                "{what} needs Open Stomp build {build} or later; this pedal runs {}. Install a newer build first.",
                v.as_deref().map_or("an older build".to_owned(), |v| v.split(" model=").next().unwrap_or(v).to_owned())
            )),
        }
    }

    fn unit_crcs(&mut self) -> Io<Result<Vec<(String, u32)>, String>> {
        let regions: Vec<(String, u32, u32)> = crate::install::ID_REGIONS.iter().map(|(n, a, l)| (n.to_string(), *a, *l)).collect();
        self.flash_crcs(&regions)
    }

    /// Each area, 256 KB at a time: does the pedal hold `areas`? `build`: only what a restore writes on that one (None: all).
    fn data_verify(&mut self, areas: &[Vec<u8>], build: Option<u32>) -> Io<bool> {
        for (a, (&(off, len), d)) in fw_data::AREAS.iter().zip(areas).enumerate() {
            for (at, n) in pieces(build.map_or(len, |b| fw_data::takes(a, b)), fw_data::CRC_PIECE) {
                if self.with_link(|l| l.flashcrc(off + at, n))? != Some(fw_convert::crc32(&d[at as usize..(at + n) as usize])) {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    /// Read the data areas, check them against the pedal's own CRCs, and save a new data backup.
    pub(super) fn data_backup(&mut self) -> Io<Outcome> {
        if let Err(e) = self.data_ready(fw_data::BACKUP_BUILD, "Backing up the pedal's data") {
            return Ok(Some(Err(e)));
        }
        let Some(dir) = self.shared.data_dir.lock().unwrap().clone() else { return Ok(Some(Err("No folder for data backups.".into()))) };
        self.shared.cancel.store(false, Ordering::SeqCst);
        self.busy("Backing up the pedal's data".into());
        let unit = match self.unit_crcs()? {
            Ok(u) => u,
            Err(e) => return Ok(Some(Err(e))),
        };
        self.read_slots()?;
        self.read_presets()?;
        let from = fw_data::areas_of(self.build());
        let total: usize = from.iter().map(|a| a.1.div_ceil(fw_data::READ_CHUNK) as usize).sum();
        let mut done = 0;
        let mut areas = Vec::new();
        for &(off, len) in from {
            let mut d = Vec::with_capacity(len as usize);
            for (at, n) in pieces(len, fw_data::READ_CHUNK) {
                if self.shared.cancel.load(Ordering::SeqCst) {
                    return Ok(Some(Err("Data backup cancelled; nothing was saved.".into())));
                }
                self.show_progress(format!("Reading the pedal's data: {}%", done * 100 / total), done, total, true);
                match self.with_link(|l| l.flashread(off + at, n))? {
                    Ok(b) => d.extend_from_slice(&b),
                    Err(e) => return Ok(Some(Err(format!("Reading the pedal's data failed at {:#x}: {e}. Nothing was saved.", off + at)))),
                }
                done += 1;
            }
            areas.push(d);
        }
        self.show_progress("Checking what was read".into(), total, total, false);
        if !self.data_verify(&areas, None)? {
            return Ok(Some(Err("What was read doesn't match what the pedal holds (the check after reading failed). Nothing was saved; try again.".into())));
        }
        let (version, summary) = {
            let s = self.state();
            let effects = s.modules.iter().flatten().filter(|m| m.place == "installed").map(|m| m.name.clone()).collect();
            let shells = s.shells.iter().flat_map(|l| &l.list).filter(|x| !x.factory).map(|x| x.name.clone()).collect();
            (s.version.clone(), Summary { effects, shells, ..Summary::of(&s.presets, &s.nam_slots, &s.ir_slots) })
        };
        let now = chrono::Local::now();
        let meta = DataMeta::new(version.as_deref(), unit, &areas, summary, now);
        Ok(Some(match (DataStore { dir }).save(&meta, &areas, now) {
            Ok(info) => {
                self.set(|s| s.last_data_backup = Some(info.file.clone()));
                Ok(format!("Saved the pedal's data to {}.", info.file))
            }
            Err(e) => Err(format!("Couldn't save the data backup: {e}")),
        }))
    }

    /// Put a data backup back: each 16 KB block whose CRC differs is written (`datawrite`), then the areas are checked.
    ///
    /// Build 195 keeps the slots, effects and shells in one storage and writes raw blocks into it only after `poolraw on`,
    /// until it restarts: sent before the first block that differs. A backup without the third area has all its slots at
    /// the old places; those the pedal has elsewhere would then be there twice: `pooldrop slots` erases them first.
    pub(super) fn data_restore(&mut self, path: &str, allow_other: bool) -> Io<Outcome> {
        if let Err(e) = self.data_ready(fw_data::RESTORE_BUILD, "Putting data back") {
            return Ok(Some(Err(e)));
        }
        let (meta, mut areas) = match fw_data::read_file(Path::new(path)) {
            Ok(x) => x,
            Err(e) => return Ok(Some(Err(format!("That data backup can't be used: {e}")))),
        };
        fw_data::blank_crash_record(&mut areas);                 // (an old crash record is not data to put back)
        self.shared.cancel.store(false, Ordering::SeqCst);
        self.busy("Checking which pedal this is".into());
        let unit = match self.unit_crcs()? {
            Ok(u) => u,
            Err(e) => return Ok(Some(Err(e))),
        };
        let model = self.state().version.as_deref().and_then(|v| fw_data::parse_version(v).1);
        let other_model = meta.model_id.zip(model).is_some_and(|(a, b)| a != b);
        if !allow_other && (!meta.same_unit(&unit) || other_model) {
            return Ok(Some(Err("This data backup was made on another pedal. Confirm that it should go on this one to put it back.".into())));
        }
        let build = self.build();
        if let Some(why) = fw_data::wrong_build(&meta, build) {
            return Ok(Some(Err(format!("{why} Nothing was written."))));
        }
        let mut left = 0;
        if fw_data::converts(&meta, build) && areas.len() > 2 {
            self.busy("Laying the data out for this firmware".into());
            let (old, report) = crate::fw_layout::for_build(&areas, build);
            areas = old;
            left = report.left_out.len();
        }
        // build 200 stores things in more places than an older backup has: whatever the pedal has there would be there twice, or come back
        if build >= fw_data::WIDE_BUILD && areas.len() == 3 {
            areas.extend(fw_data::AREAS[3..].iter().map(|a| vec![0xFF; a.1 as usize]));
        }
        let blocks = fw_data::blocks(areas.len(), build);
        let total = blocks.len();
        let (mut written, mut skipped) = (0, 0);
        let mut touched = false;
        let mut raw = build < fw_data::POOL_BUILD;
        let mut stop: Option<String> = None;
        if build >= fw_data::POOL_BUILD && areas.len() < 3 {
            if let Err(e) = self.with_link(|l| l.ask("pooldrop slots", Duration::from_secs(60)))? {
                return Ok(Some(Err(format!("The pedal couldn't make room for the backup: {e}. Restore again."))));
            }
            touched = true;
        }
        for (i, &(a, off, at)) in blocks.iter().enumerate() {
            if self.shared.cancel.load(Ordering::SeqCst) {
                stop = Some("Stopped part way.".into());
                break;
            }
            self.show_progress(format!("Putting the data back: {written} blocks written, {skipped} already the same"), i, total, true);
            let data = &areas[a][at..at + fw_data::WRITE_BLOCK as usize];
            let want = fw_convert::crc32(data);
            match self.with_link(|l| l.flashcrc(off, fw_data::WRITE_BLOCK))? {
                Some(c) if c == want => {
                    skipped += 1;
                    continue;
                }
                Some(_) => {}
                None => {
                    stop = Some(format!("The pedal didn't say what it holds at {off:#x}."));
                    break;
                }
            }
            touched = true;
            if !raw {
                if let Err(e) = self.with_link(|l| l.ask("poolraw on", Duration::from_secs(3)))? {
                    stop = Some(format!("The pedal didn't let its storage be written: {e}."));
                    break;
                }
                raw = true;
            }
            match self.with_link(|l| l.datawrite(off, data))? {
                Ok(()) => written += 1,
                Err(e) => {
                    stop = Some(format!("The pedal refused the block at {off:#x}: {e}."));
                    break;
                }
            }
        }
        if touched {
            self.set(|s| s.restart_needed = true);
        }
        let restart = if touched { format!(" {}", fw_data::RESTART) } else { String::new() };
        if let Some(why) = stop {
            let state = if touched { " Part of the data was put back; restore again to finish." } else { " Nothing was written." };
            return Ok(Some(Err(format!("{why}{state}{restart}"))));
        }
        self.show_progress("Checking the pedal's data".into(), total, total, false);
        if !self.data_verify(&areas, Some(build))? {
            return Ok(Some(Err(format!("The check after writing failed: the pedal doesn't hold the backup's data. Restore again.{restart}"))));
        }
        let gone = match left {
            0 => String::new(),
            1 => " One thing in it doesn't work with this firmware and was left out.".into(),
            n => format!(" {n} things in it don't work with this firmware and were left out."),
        };
        Ok(Some(Ok(if written == 0 && !touched {
            "The pedal already holds exactly this data; nothing was written.".into()
        } else {
            format!("Put the data back: {written} blocks written, {skipped} already the same.{gone}{restart}")
        })))
    }

    /// Preset `i` (0-based) from its sector: None when empty.
    pub(super) fn preset_image(&mut self, i: usize) -> Io<Result<Option<Preset>, String>> {
        Ok(self.with_link(|l| l.flashread(fw_presets::preset_offset(i), fw_presets::SECTOR as u32))?.map(|b| Preset::parse(&b)))
    }

    /// Slot `i`'s header: None when empty.
    pub(super) fn slot_header(&mut self, kind: Kind, i: usize) -> Io<Result<Option<SlotHeader>, String>> {
        let Some(at) = self.slot_at(kind, i) else { return Ok(Ok(None)) };
        let r = self.with_link(|l| l.flashread(at, fw_presets::SLOT_HDR as u32))?;
        Ok(r.map(|h| fw_presets::parse_header(kind, &h)))
    }

    /// Slot `i`'s whole image (header + payload), checked: Ok(None) when empty, Err(why) when it can't be read or used.
    pub(super) fn slot_whole(&mut self, kind: Kind, i: usize) -> Io<Result<Option<SlotWhole>, String>> {
        let h = match self.slot_header(kind, i)? {
            Ok(Some(h)) => h,
            Ok(None) => return Ok(Ok(None)),
            Err(e) => return Ok(Err(e)),
        };
        let len = (fw_presets::SLOT_HDR + h.payload_len as usize) as u32;
        let Some(at) = self.slot_at(kind, i) else { return Ok(Ok(None)) };
        Ok(match self.with_link(|l| l.flashread(at, len))? {
            Ok(img) => fw_presets::check_image(kind, &img).map(|h| Some((h, img))),
            Err(e) => Err(e),
        })
    }

    /// The headers of the used slots of a kind (the `slots` list says which are used); None: empty.
    fn slot_headers(&mut self, kind: Kind) -> Io<Result<Vec<Option<SlotHeader>>, String>> {
        let list = self.slots_of(kind);
        let mut out = Vec::with_capacity(list.len());
        for (i, used) in list.iter().enumerate() {
            if used.is_none() || !fw_presets::is_slot(i) {
                out.push(None);
                continue;
            }
            match self.slot_header(kind, i)? {
                Ok(h) => out.push(h),
                Err(e) => return Ok(Err(e)),
            }
        }
        Ok(Ok(out))
    }

    /// Export preset `which` (0-based), or every used one, with the NAM models and IRs they use.
    pub(super) fn preset_export(&mut self, which: Option<usize>, path: &str) -> Io<Outcome> {
        if let Err(e) = self.data_ready(fw_presets::EXPORT_BUILD, "Exporting presets") {
            return Ok(Some(Err(e)));
        }
        self.busy("Exporting presets".into());
        self.read_presets()?;
        let numbers: Vec<usize> = match which {
            Some(i) => vec![i],
            None => self.state().presets.iter().enumerate().filter(|(_, n)| n.is_some()).map(|(i, _)| i).collect(),
        };
        if numbers.is_empty() {
            return Ok(Some(Err("The pedal has no presets to export.".into())));
        }
        let single = which.is_some();
        let mut entries = Vec::new();
        let mut images: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        let mut seen = ExportSlots::new();
        let total = numbers.len();
        for (n, &i) in numbers.iter().enumerate() {
            self.show_progress(format!("Exporting preset {} of {total}", n + 1), n, total, false);
            let p = match self.preset_image(i)? {
                Ok(Some(p)) => p,
                Ok(None) if single => return Ok(Some(Err(format!("Preset {} is empty.", i + 1)))),
                Ok(None) => continue,
                Err(e) => return Ok(Some(Err(format!("Reading preset {} failed: {e}", i + 1)))),
            };
            if let Some((k, _)) = p.values.iter().find(|(_, v)| !v.is_finite()) {
                return Ok(Some(Err(format!("Preset {} “{}” has a value {k} that isn't a number; it can't be exported.", i + 1, p.name))));
            }
            let mut notes = Vec::new();
            let mut refs = [None, None, None, None];
            for (r, &(kind, key, pos)) in fw_presets::SLOT_KEYS.iter().enumerate() {
                // (build 139: the second Amp's model / Cab's IR only while it is in the preset's chain)
                if pos.is_some_and(|pos| !p.values.iter().any(|(k, v)| k == pos && *v >= -0.5)) {
                    continue;
                }
                let what = if r >= 2 { format!("second {}", kind.what()) } else { kind.what().to_string() };
                let slot = match p.slot_ref(key) {
                    Some(fw_presets::M_USB) => {
                        notes.push(format!("Its {what} is the last USB upload; not included."));
                        continue;
                    }
                    Some(s) if fw_presets::is_slot(s as usize) => s as usize,
                    _ => {
                        notes.push(format!("Its {what} number isn't a slot; not included."));
                        continue;
                    }
                };
                match self.export_slot(kind, slot, single, &mut seen, &mut images)? {
                    Ok((file, h)) => refs[r] = Some(fw_presets::slot_ref_in(file, &h, slot)),
                    Err(note) => notes.push(note),
                }
            }
            let [nam, ir, nam2, ir2] = refs;
            entries.push(PresetEntry { number: Some(i + 1), name: p.name, values: p.values, nam, ir, nam2, ir2, notes });
        }
        let version = self.state().version.clone();
        if let Err(e) = fw_presets::write_file(Path::new(path), single, &entries, &images, version.as_deref(), chrono::Local::now()) {
            return Ok(Some(Err(format!("Couldn't save the export: {e}"))));
        }
        let file = Path::new(path).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
        Ok(Some(Ok(if single {
            let e = &entries[0];
            let notes = if e.notes.is_empty() { String::new() } else { format!(" {}", e.notes.join(" ")) };
            format!("Exported “{}” to {file}.{notes}", e.name)
        } else {
            let left_out = entries.iter().filter(|e| !e.notes.is_empty()).count();
            let notes = if left_out == 0 { String::new() } else { format!(" {left_out} of them without a model or IR (the last USB upload, or an empty slot).") };
            format!("Exported {} presets and {} models and IRs to {file}.{notes}", entries.len(), images.len())
        })))
    }

    /// For an export: `kind`'s slot `slot`, its file in the export (its image added to `images`) and its header, or
    /// why it isn't included. Each slot is read once (`seen`), however many presets use it.
    fn export_slot(
        &mut self,
        kind: Kind,
        slot: usize,
        single: bool,
        seen: &mut ExportSlots,
        images: &mut BTreeMap<String, Vec<u8>>,
    ) -> Io<Result<(String, SlotHeader), String>> {
        let key = (fw_presets::kind_code(kind), slot);
        if let Some(g) = seen.get(&key) {
            return Ok(g.clone());
        }
        let what = kind.what();
        let g = match self.slot_whole(kind, slot)? {
            Ok(Some((h, img))) => {
                let mut file = fw_presets::slot_file(kind, h.payload_crc, single);
                if images.get(&file).is_some_and(|x| *x != img) {
                    // (build 139, one preset: the second Amp's model / Cab's IR, when it differs from the first's)
                    file = file.replace(".osslot", "2.osslot");
                }
                images.insert(file.clone(), img);
                Ok((file, h))
            }
            Ok(None) => Err(format!("Its {what} slot {} is empty; not included.", slot + 1)),
            Err(e) => Err(format!("Its {what} in slot {} can't be used ({e}); not included.", slot + 1)),
        };
        seen.insert(key, g.clone());
        Ok(g)
    }

    /// Read and check an export, then plan it against the pedal as it is now.
    pub(super) fn import_plan(&mut self, path: &str, mode: ImportMode) -> Io<Result<(fw_presets::Pack, ImportPlan), String>> {
        if let Err(e) = self.data_ready(fw_presets::IMPORT_BUILD, "Importing presets") {
            return Ok(Err(e));
        }
        let pack = match fw_presets::read_file(Path::new(path)) {
            Ok(p) => p,
            Err(e) => return Ok(Err(format!("That file can't be imported: {e}"))),
        };
        self.read_presets()?;
        self.read_slots()?;
        let needs = |k: Kind| pack.slots.values().any(|(h, _)| h.kind == k);
        let mut heads = [Vec::new(), Vec::new()];
        for (n, kind) in [(0, Kind::Nam), (1, Kind::Ir)] {
            if needs(kind) {
                match self.slot_headers(kind)? {
                    Ok(h) => heads[n] = h,
                    Err(e) => return Ok(Err(format!("Reading the pedal's slots failed: {e}"))),
                }
            }
        }
        let presets = self.state().presets.clone();
        if presets.len() != fw_presets::PRESET_COUNT {
            return Ok(Err("The pedal's presets couldn't be read.".into()));
        }
        let file = Path::new(path).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
        let mut plan = fw_presets::plan(&pack, &file, &presets, &heads[0], &heads[1], mode);
        // build 195: room for all the new models and IRs, before the first is saved
        if let Some(room) = self.state().room && plan.problem.is_none() {
            let need: u32 = plan.slots.iter().filter(|s| !s.reuse).map(|s| super::taken(pack.slots[&s.file].1.len())).sum();
            if need > room.free {
                let kb = |n: u32| n.div_ceil(1024);
                plan.short = Some(need);
                plan.problem = Some(format!("There isn't enough room on the pedal: its new models and IRs take {} KB, and {} KB are free. Delete models, IRs, effects or shells first.", kb(need), kb(room.free)));
            }
        }
        Ok(Ok((pack, plan)))
    }

    /// Import: plan again, refuse on any problem (nothing written), then the new models (`upload` + `save`), then
    /// each preset's sector (`datawrite`), then read the lists again.
    pub(super) fn preset_import(&mut self, path: &str, mode: ImportMode, confirm: bool) -> Io<Outcome> {
        self.busy("Checking the import".into());
        let (pack, plan) = match self.import_plan(path, mode)? {
            Ok(x) => x,
            Err(e) => return Ok(Some(Err(e))),
        };
        if let Some(p) = &plan.problem {
            if let Some(need) = plan.short {
                self.no_room("files", &plan.file, need as usize);
            }
            return Ok(Some(Err(format!("{p} Nothing was imported."))));
        }
        if plan.replaces() > 0 && !confirm {
            return Ok(Some(Err("This import replaces presets on the pedal; confirm that first. Nothing was imported.".into())));
        }
        let new: Vec<&fw_presets::PlanSlot> = plan.slots.iter().filter(|s| !s.reuse).collect();
        let total = new.len() + plan.presets.len();
        let mut done = 0;
        for s in &new {
            self.show_progress(format!("Importing: saving {} “{}” to slot {}", s.kind.what(), s.name, s.slot), done, total, false);
            let c = fw_convert::Converted { image: pack.slots[&s.file].1.clone(), name: s.name.clone(), description: String::new(), skip: 0 };
            if let Err(e) = self.put(s.kind, &c, Some((s.slot - 1) as u16))? {
                self.read_slots()?;
                return Ok(Some(Err(format!("Importing stopped: {e}. No preset was written."))));
            }
            done += 1;
        }
        let mut written = Vec::new();
        for (i, pp) in plan.presets.iter().enumerate() {
            self.show_progress(format!("Importing: preset {} “{}”", pp.to, pp.name), done, total, false);
            let sector = match fw_presets::preset_for(&pack, &plan, i).and_then(|p| p.sector()) {
                Ok(s) => s,
                Err(e) => return Ok(Some(Err(format!("Importing stopped at “{}”: {e}", pp.name)))),
            };
            let off = fw_presets::preset_offset(pp.to - 1);
            let r = self.with_link(|l| l.datawrite(off, &sector))?;
            if let Err(e) = r {
                self.read_presets()?;
                let before = if written.is_empty() { String::new() } else { format!(" Imported before it: {}.", written.join(", ")) };
                return Ok(Some(Err(format!("The pedal refused preset {} “{}”: {e}.{before}", pp.to, pp.name))));
            }
            written.push(format!("{} “{}”", pp.to, pp.name));
            done += 1;
        }
        self.read_slots()?;
        self.read_presets()?;
        let reused = plan.slots.len() - new.len();
        Ok(Some(Ok(format!(
            "Imported {} into {}. {} new models and IRs saved, {reused} already on the pedal.",
            if plan.presets.len() == 1 { format!("“{}”", plan.presets[0].name) } else { format!("{} presets", plan.presets.len()) },
            if plan.presets.len() == 1 { format!("preset {}", plan.presets[0].to) } else { "the pedal".into() },
            new.len()
        ))))
    }

    /// `flashcrc <offset> <length>` for each region; Err when the firmware doesn't know it (before build 66).
    pub(super) fn flash_crcs(&mut self, regions: &[(String, u32, u32)]) -> Io<Result<Vec<(String, u32)>, String>> {
        let mut out = Vec::new();
        for (name, off, len) in regions {
            let (off, len) = (*off, *len);
            let cmd = format!("flashcrc {off} {len}");
            match self.with_link(|l| l.line(&cmd, |t| crate::install::parse_flashcrc(t, off, len)))? {
                Some(crc) => out.push((name.clone(), crc)),
                None => return Ok(Err("This pedal's firmware can't say which backup is its own (that needs build 66 or later).".into())),
            }
        }
        Ok(Ok(out))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn pieces_cover_the_length() {
        assert_eq!(super::pieces(10, 4).collect::<Vec<_>>(), vec![(0, 4), (4, 4), (8, 2)]);
        assert_eq!(super::pieces(8, 4).collect::<Vec<_>>(), vec![(0, 4), (4, 4)]);
        assert_eq!(super::pieces(0, 4).count(), 0);
    }
}
