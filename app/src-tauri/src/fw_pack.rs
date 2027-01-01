//! Custom firmware: NAM / IR packs for bulk import. A faithful port of open-stomp-firmware's
//! tools/oslink.py (`collect`, `pack_names`, `_clean`, `_tokens`, the plan in `import_files`), so the Manager
//! finds and names files exactly as `oslink.py import` does. Since v37 the pedal groups slots named
//! "Model | Variant" into a Model list and a Variant list.

use crate::fw::Kind;
use serde::Serialize;
use std::io::Read;
use std::path::{Path, PathBuf};

/// The file types a pack holds (oslink.py EXTS).
pub const EXTS: [&str; 2] = [".nam", ".wav"];
/// Longest slot name (the v37 header).
const NAME_MAX: usize = 47;

/// Where a pack's file is: on disk, or a member of a zip.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    File(PathBuf),
    Zip(PathBuf, String),
}

impl Source {
    pub fn read(&self) -> Result<Vec<u8>, String> {
        match self {
            Source::File(p) => std::fs::read(p).map_err(|e| format!("couldn't read it: {e}")),
            Source::Zip(z, member) => {
                let f = std::fs::File::open(z).map_err(|e| format!("couldn't open the zip: {e}"))?;
                let mut a = zip::ZipArchive::new(f).map_err(|e| format!("not a zip: {e}"))?;
                let mut m = a.by_name(member).map_err(|e| format!("not in the zip: {e}"))?;
                let mut out = Vec::new();
                m.read_to_end(&mut out).map_err(|e| format!("couldn't unpack it: {e}"))?;
                Ok(out)
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct PackFile {
    /// For messages: the path, or "pack.zip:member".
    pub display: String,
    /// The name it gets before pack naming: its path in the pack, words joined by spaces, no extension.
    pub rel: String,
    pub source: Source,
}

#[derive(Clone, Debug)]
pub struct Pack {
    pub model: String,
    pub files: Vec<PackFile>,
}

/// A name the pedal can show: ASCII, '_' as spaces, single spaces, no '|' (the Model / Variant separator).
pub fn clean(s: &str) -> String {
    let s: String = s
        .chars()
        .map(|c| if (' '..'\x7f').contains(&c) { c } else { '?' })
        .map(|c| match c {
            '_' => ' ',
            '|' => '/',
            c => c,
        })
        .collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Words: split at whitespace and - _ . , ( ) [ ].
pub fn tokens(s: &str) -> Vec<String> {
    s.split(|c: char| c.is_whitespace() || "-_.,()[]".contains(c)).filter(|t| !t.is_empty()).map(String::from).collect()
}

fn cut(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// Python's `s[:n]` (characters; a negative n counts from the end).
fn head(s: &str, n: isize) -> String {
    let len = s.chars().count() as isize;
    let n = if n < 0 { (len + n).max(0) } else { n.min(len) };
    s.chars().take(n as usize).collect()
}

fn clen(s: &str) -> isize {
    s.chars().count() as isize
}

/// s cut to n characters, at a word boundary if that keeps at least half (oslink._cut_words).
fn cut_words(s: &str, n: isize) -> String {
    if clen(s) <= n {
        return s.to_string();
    }
    let h = head(s, n + 1);
    let c = match h.rfind(' ') {
        Some(i) => h[..i].trim_end().to_string(),
        None => h.trim_end().to_string(),
    };
    if clen(&c) >= n.div_euclid(2) { c } else { head(s, n).trim_end().to_string() }
}

/// v in n characters: its last words kept whole, the middle cut ("Gain 10 Ultra Lo..MD 421") (oslink._shorten).
fn shorten(v: &str, n: isize) -> String {
    if clen(v) <= n {
        return v.to_string();
    }
    let mut w: Vec<&str> = v.split(' ').collect();
    let mut tail = String::new();
    let join = |a: &str, t: &str| if t.is_empty() { a.to_string() } else { format!("{a} {t}") };
    while w.len() > 1 && clen(&join(w[w.len() - 1], &tail)) <= n.div_euclid(2) {
        tail = join(w.pop().unwrap(), &tail);
        if clen(&tail) >= 6 {
            break;
        }
    }
    if tail.is_empty() {
        return head(v, n).trim_end().to_string();
    }
    let front = cut_words(&w.join(" "), n - clen(&tail) - 2);
    format!("{}..{tail}", front.trim_end_matches([' ', '-']))
}

/// Names for a pack's files (of one kind): one file -> its own name; more -> "Model | Variant", the variants
/// without the words they all start or end with (or that repeat the model's name), 47 characters at most, unique
/// after any cutting (the model is cut, the same for the whole pack, only as far as its longest variant needs).
pub fn pack_names(model: &str, variants: &[String]) -> Vec<String> {
    // "Ampeg SVT - DI - 4x10 - 8x10 -": no trailing " -"
    let cleaned = clean(model);
    let trimmed = cleaned.trim_end_matches([' ', '-', '.', ',', ':', ';']);
    let model = if trimmed.is_empty() { cleaned.clone() } else { trimmed.to_string() };
    if variants.len() == 1 {
        return vec![cut(&clean(&variants[0]), NAME_MAX)];
    }
    let toks: Vec<Vec<String>> = variants.iter().map(|v| tokens(&clean(v))).collect();
    let same = |f: &dyn Fn(&Vec<String>) -> String| {
        let mut it = toks.iter().map(f);
        let first = it.next();
        first.is_some_and(|x| it.all(|y| y == x))
    };
    let mut k = 0; // words every variant starts with
    while toks.iter().all(|t| t.len() > k + 1) && same(&|t| t[k].to_lowercase()) {
        k += 1;
    }
    let mut e = 0; // and words they all end with ("lite")
    while toks.iter().all(|t| t.len() > k + e + 1) && same(&|t| t[t.len() - 1 - e].to_lowercase()) {
        e += 1;
    }
    let mt: Vec<String> = tokens(&model).iter().map(|t| t.to_lowercase()).collect();
    let vs: Vec<String> = toks
        .iter()
        .map(|t| {
            let mut t = &t[k.min(t.len() - e)..t.len() - e];
            while t.len() > 1 && mt.contains(&t[0].to_lowercase()) {
                t = &t[1..]; // "Twin Clean G3" in model "Twin": "Clean G3"
            }
            let v = t.join(" ");
            if v.is_empty() { "Default".to_string() } else { v }
        })
        .collect();
    // 44 characters for "Model" + "Variant" (+ " | "): the model (the same for the whole pack) gives way to the
    // longest variant down to 16; a variant still too long is cut
    let longest = vs.iter().map(|v| clen(v)).max().unwrap_or(0);
    let m = cut_words(&model, 16.max(44 - longest));
    let room = 44 - clen(&m);
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for v in &vs {
        let base = shorten(v, room); // unique after cutting: " 2", " 3", ...
        let mut v = base.clone();
        let mut n = 1;
        while seen.contains(&v.to_lowercase()) {
            n += 1;
            let suffix = format!(" {n}");
            v = format!("{}{suffix}", head(&base, room - clen(&suffix)).trim_end());
        }
        seen.insert(v.to_lowercase());
        out.push(format!("{m} | {v}"));
    }
    out
}

fn ext_of(name: &str) -> Option<&'static str> {
    let l = name.to_lowercase();
    EXTS.into_iter().find(|e| l.ends_with(e))
}

/// Python's `Path.suffix.lower()`: from the last dot, unless the name starts with it.
fn suffix(p: &Path) -> String {
    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    match name.rfind('.') {
        Some(i) if i > 0 && i + 1 < name.len() => name[i..].to_lowercase(),
        _ => String::new(),
    }
}

fn has_ext(p: &Path) -> bool {
    EXTS.contains(&suffix(p).as_str())
}

fn hidden(p: &Path) -> bool {
    p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'))
}

/// A path's parts as Python compares paths (part by part), for sorting like `sorted(paths)`: by its components, so
/// the order is the same with Windows' separators.
fn parts_key(p: &Path) -> Vec<String> {
    p.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect()
}

fn sorted(mut v: Vec<PathBuf>) -> Vec<PathBuf> {
    v.sort_by_key(|p| parts_key(p));
    v
}

fn list_dir(d: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(d).map(|rd| rd.flatten().map(|e| e.path()).collect()).unwrap_or_default()
}

/// Everything under `d` (Path.rglob("*"): not into symlinked folders).
fn walk(d: &Path, out: &mut Vec<PathBuf>) {
    for p in list_dir(d) {
        let real_dir = std::fs::symlink_metadata(&p).is_ok_and(|m| m.is_dir());
        out.push(p.clone());
        if real_dir {
            walk(&p, out);
        }
    }
}

fn rglob(d: &Path) -> Vec<PathBuf> {
    let mut v = Vec::new();
    walk(d, &mut v);
    v
}

/// Its parts from `strip` on, joined by spaces, without the last part's extension.
fn rel_name(parts: &[String]) -> String {
    let mut parts = parts.to_vec();
    if let Some(last) = parts.last_mut()
        && let Some(i) = last.rfind('.').filter(|&i| i > 0)
    {
        last.truncate(i);
    }
    parts.join(" ")
}

fn zip_pack(z: &Path, packs: &mut Vec<Pack>, notes: &mut Vec<String>) {
    let zname = z.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let names: Vec<String> = match std::fs::File::open(z).map_err(|e| e.to_string()).and_then(|f| zip::ZipArchive::new(f).map_err(|e| e.to_string())) {
        Ok(a) => a.file_names().filter_map(|n| n.ok().map(|n| n.into_owned())).collect(),
        Err(e) => {
            notes.push(format!("{zname}: not a zip ({e})"));
            return;
        }
    };
    let split = |n: &str| -> Vec<String> { n.split('/').filter(|p| !p.is_empty() && *p != ".").map(String::from).collect() };
    let mut mem: Vec<String> = names
        .into_iter()
        .filter(|n| ext_of(n).is_some() && !n.contains("__MACOSX") && !split(n).last().is_some_and(|l| l.starts_with('.')))
        .collect();
    let parts: Vec<Vec<String>> = mem.iter().map(|n| split(n)).collect();
    let mut top: Vec<&String> = parts.iter().filter(|p| p.len() > 1).map(|p| &p[0]).collect();
    top.sort();
    top.dedup();
    let strip = usize::from(top.len() == 1 && parts.iter().all(|p| p.len() > 1));
    let model = if strip == 1 {
        top[0].clone()
    } else {
        // Path(name).stem
        match zname.rfind('.').filter(|&i| i > 0) {
            Some(i) => zname[..i].to_string(),
            None => zname.clone(),
        }
    };
    mem.sort();
    let files: Vec<PackFile> = mem
        .into_iter()
        .map(|n| PackFile {
            display: format!("{zname}:{n}"),
            rel: rel_name(&split(&n)[strip.min(split(&n).len())..]),
            source: Source::Zip(z.to_path_buf(), n),
        })
        .collect();
    if !files.is_empty() {
        packs.push(Pack { model, files });
    }
}

fn dir_pack(d: &Path, packs: &mut Vec<Pack>) {
    let files = sorted(rglob(d).into_iter().filter(|f| has_ext(f) && !hidden(f) && f.is_file()).collect());
    if files.is_empty() {
        return;
    }
    let model = d.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let files = files
        .into_iter()
        .map(|f| {
            let parts: Vec<String> = f.strip_prefix(d).unwrap_or(&f).iter().map(|s| s.to_string_lossy().into_owned()).collect();
            PackFile { display: f.to_string_lossy().into_owned(), rel: rel_name(&parts), source: Source::File(f) }
        })
        .collect();
    packs.push(Pack { model, files });
}

fn zips_under(d: &Path) -> Vec<PathBuf> {
    // rglob("*.zip"): case-sensitive, as on Linux / macOS
    sorted(rglob(d).into_iter().filter(|p| p.to_string_lossy().ends_with(".zip") && p.is_file()).collect())
}

/// The packs among `paths`: each zip, folder holding files, or loose file is a pack; a folder holding only
/// folders and zips is a folder of packs. `notes` gets what was skipped.
pub fn collect(paths: &[String], notes: &mut Vec<String>) -> Vec<Pack> {
    let mut packs = Vec::new();
    for p in paths.iter().map(PathBuf::from) {
        if p.is_dir() {
            let direct = list_dir(&p).iter().any(|f| has_ext(f));
            if direct {
                dir_pack(&p, &mut packs); // the folder is a pack
                for z in zips_under(&p) {
                    zip_pack(&z, &mut packs, notes);
                }
            } else {
                // a folder of packs: each subfolder / zip
                for sub in sorted(list_dir(&p)) {
                    if sub.is_dir() {
                        for z in zips_under(&sub) {
                            zip_pack(&z, &mut packs, notes);
                        }
                        dir_pack(&sub, &mut packs);
                    } else if suffix(&sub) == ".zip" {
                        zip_pack(&sub, &mut packs, notes);
                    }
                }
            }
        } else if suffix(&p) == ".zip" {
            zip_pack(&p, &mut packs, notes);
        } else if has_ext(&p) {
            let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            packs.push(Pack { model: stem.clone(), files: vec![PackFile { display: p.to_string_lossy().into_owned(), rel: stem, source: Source::File(p) }] });
        } else {
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            notes.push(format!("{name}: not a .nam / .wav file, a .zip or a folder"));
        }
    }
    packs
}

/// New model names for packs, by their place in [`collect`]'s list (the user named them in the preview). A name that
/// cleans to nothing keeps the pack's own.
pub type Renames = std::collections::BTreeMap<usize, String>;

/// `packs` with the new names from `renames`.
pub fn renamed(mut packs: Vec<Pack>, renames: &Renames) -> Vec<Pack> {
    for (i, p) in packs.iter_mut().enumerate() {
        if let Some(n) = renames.get(&i).map(|n| clean(n)).filter(|n| !n.is_empty()) {
            p.model = n;
        }
    }
    packs
}

/// One file to import, named as oslink.py names it.
#[derive(Clone, Debug)]
pub struct Planned {
    pub display: String,
    pub name: String,
    pub kind: Kind,
    pub source: Source,
}

/// The import plan: each pack's NAMs, then its IRs, named apart.
pub fn plan(packs: &[Pack]) -> Vec<Planned> {
    let mut out = Vec::new();
    for p in packs {
        for (kind, ext) in [(Kind::Nam, ".nam"), (Kind::Ir, ".wav")] {
            let fs: Vec<&PackFile> = p.files.iter().filter(|f| f.display.to_lowercase().ends_with(ext)).collect();
            if fs.is_empty() {
                continue;
            }
            let names = pack_names(&p.model, &fs.iter().map(|f| f.rel.clone()).collect::<Vec<_>>());
            for (f, name) in fs.into_iter().zip(names) {
                out.push(Planned { display: f.display.clone(), name, kind, source: f.source.clone() });
            }
        }
    }
    out
}

/// What would happen to each planned file, given the pedal's slots (before converting: a file that won't
/// convert shows up at import time).
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PreviewItem {
    pub display: String,
    pub name: String,
    pub kind: Kind,
    /// "save" (into `slot`), "skip" (already on the pedal, in `slot`), "dup" (the same name as the earlier
    /// row `row`, so it would be skipped) or "full".
    pub action: &'static str,
    /// 0-based.
    pub slot: Option<usize>,
    /// For "dup": the earlier row with that name (1-based, as shown).
    pub row: Option<usize>,
}

#[derive(Clone, Debug, Serialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub paths: Vec<String>,
    /// Each pack's own model name, in [`collect`]'s order (the preview's names to change).
    pub packs: Vec<String>,
    /// The new names given (as the import will use them).
    pub renames: Renames,
    pub items: Vec<PreviewItem>,
    /// Things skipped, and packs that won't fit.
    pub notes: Vec<String>,
}

/// `oslink.py import --dry-run`, without converting.
/// `nam` / `ir`: the pedal's slots, as many as it has.
pub fn preview(paths: &[String], renames: &Renames, nam: &[Option<String>], ir: &[Option<String>]) -> Preview {
    let mut notes = Vec::new();
    let packs = collect(paths, &mut notes);
    let own: Vec<String> = packs.iter().map(|p| p.model.clone()).collect();
    let items = plan(&renamed(packs, renames));
    let mut have = [nam.to_vec(), ir.to_vec()];
    for (i, kind) in [Kind::Nam, Kind::Ir].into_iter().enumerate() {
        let need = items.iter().filter(|p| p.kind == kind && !have[i].iter().any(|s| s.as_deref() == Some(p.name.as_str()))).count();
        let free = have[i].iter().filter(|s| s.is_none()).count();
        // (a list longer than 100: as many as there is room for, which the import says)
        if need > free && have[i].len() <= crate::fw_presets::SLOT_COUNT {
            let what = if kind == Kind::Nam { "NAM" } else { "IR" };
            notes.push(format!("{need} {what} files to import, {free} free {what} slots: the last {} won't fit", need - free));
        }
    }
    let on_pedal = have.clone();
    let mut planned: std::collections::HashMap<(usize, String), usize> = Default::default();
    let mut out = Vec::new();
    for (i, p) in items.into_iter().enumerate() {
        let k = if p.kind == Kind::Nam { 0 } else { 1 };
        let h = &mut have[k];
        let (action, slot, row) = if let Some(n) = on_pedal[k].iter().position(|s| s.as_deref() == Some(p.name.as_str())) {
            ("skip", Some(n), None)
        } else if let Some(&r) = planned.get(&(k, p.name.clone())) {
            ("dup", None, Some(r))
        } else if let Some(n) = crate::fw_presets::free_slot(h) {
            h.resize(h.len().max(n + 1), None);
            h[n] = Some(p.name.clone());
            planned.insert((k, p.name.clone()), i + 1);
            ("save", Some(n), None)
        } else {
            planned.insert((k, p.name.clone()), i + 1);
            ("full", None, None)
        };
        out.push(PreviewItem { display: p.display, name: p.name, kind: p.kind, action, slot, row });
    }
    Preview { paths: paths.to_vec(), packs: own, renames: renames.clone(), items: out, notes }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn v(x: &[&str]) -> Vec<String> {
        x.iter().map(|s| s.to_string()).collect()
    }

    /// Expected outputs from `oslink.pack_names` (v37), run on the same inputs.
    #[test]
    fn names_match_oslink() {
        let cases: [(&str, &[&str], &[&str]); 15] = [
            ("Fender Twin", &["Twin Clean G3", "Twin Crunch G5", "Twin Lead G7"], &["Fender Twin | Clean G3", "Fender Twin | Crunch G5", "Fender Twin | Lead G7"]),
            (
                "ML Sound Lab_Pack",
                &["MLSL 4x12 V30 SM57 lite", "MLSL 4x12 V30 R121 lite", "MLSL 4x12 G12M SM57 lite"],
                &["ML Sound Lab Pack | V30 SM57", "ML Sound Lab Pack | V30 R121", "ML Sound Lab Pack | G12M SM57"],
            ),
            ("Pack", &["only_one_file"], &["only one file"]),
            ("Amp", &["a", "a", "A"], &["Amp | a", "Amp | a 2", "Amp | A 3"]),
            ("Amp", &["x-1", "x-2"], &["Amp | 1", "Amp | 2"]),
            (
                "Some Very Long Model Name That Exceeds",
                &["Variant number one with a very long name indeed", "Variant two"],
                &["Some Very Long | number one with a very..indeed", "Some Very Long | two"],
            ),
            ("Bläh|Pipe", &["Café | 1", "Café | 2"], &["Bl?h/Pipe | 1", "Bl?h/Pipe | 2"]),
            ("Amp", &["Amp", "Amp Clean"], &["Amp | Amp", "Amp | Clean"]),
            ("JCM800", &["JCM800 (Lead) [v2].nam", "JCM800 (Rhythm) [v2]"], &["JCM800 | Lead v2 nam", "JCM800 | Rhythm v2"]),
            ("Amp", &["  spaced   out  ", "tab\there"], &["Amp | spaced out", "Amp | tab?here"]),
            // a zip named "Ampeg SVT - DI - 4x10 - 8x10 - .zip"
            (
                "Ampeg SVT - DI - 4x10 - 8x10 - ",
                &["Ampeg SVT - DI - 4x10 - 8x10 - Beta52", "Ampeg SVT - DI - 4x10 - 8x10 - SM57 off Axis"],
                &["Ampeg SVT - DI - 4x10 - 8x10 | Beta52", "Ampeg SVT - DI - 4x10 - 8x10 | SM57 off Axis"],
            ),
            // the owner's pack: two files used to become the same name
            (
                "Ampeg SVT Classic with 6x10",
                &[
                    "Ampeg SVT Classic with 6x10 - Gain 10 Ultra Lo and Ultra Hi - MD 421",
                    "Ampeg SVT Classic with 6x10 - Gain 10 Ultra Lo and Ultra Hi - SM57",
                    "Ampeg SVT Classic with 6x10 - MD 421",
                ],
                &["Ampeg SVT | Gain 10 Ultra Lo and Ultra..MD 421", "Ampeg SVT | Gain 10 Ultra Lo and Ultra Hi SM57", "Ampeg SVT | MD 421"],
            ),
            (
                "Supercalifragilisticexpialidocious Amp Collection Deluxe",
                &["Channel One Very Long Setting Name Bright Switch On SM57", "Channel One Very Long Setting Name Bright Switch On SM58", "Short"],
                &["Supercalifragilis | Channel One Very..On SM57", "Supercalifragilis | Channel One Very..On SM58", "Supercalifragilis | Short"],
            ),
            (
                "Pack",
                &["Averyveryveryverylongsinglewordvariantnamewithoutanyspaces1", "Averyveryveryverylongsinglewordvariantnamewithoutanyspaces2"],
                &["Pack | Averyveryveryverylongsinglewordvariantna", "Pack | Averyveryveryverylongsinglewordvariant 2"],
            ),
            (
                "X",
                &["Same Long Prefix Words Here And There Alpha", "Same Long Prefix Words Here And There Beta", "Other Long Prefix Words Here And There Alpha"],
                &["X | Same Long Prefix Words Here And There Alpha", "X | Same Long Prefix Words Here And There Beta", "X | Other Long Prefix Words Here..There Alpha"],
            ),
        ];
        for (model, vars, want) in cases {
            assert_eq!(pack_names(model, &v(vars)), v(want), "{model} {vars:?}");
        }
        assert_eq!(clean("a__b |c\u{e9}\t"), "a b /c??");
        assert_eq!(tokens("x-y_z.w,(a)[b]  c"), v(&["x", "y", "z", "w", "a", "b", "c"]));
    }

    fn tempdir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("fw-pack-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn file(root: &Path, rel: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b"x").unwrap();
    }

    fn zipf(root: &Path, rel: &str, members: &[&str]) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        let mut z = zip::ZipWriter::new(std::fs::File::create(p).unwrap());
        for (i, m) in members.iter().enumerate() {
            let method = if i % 2 == 0 { zip::CompressionMethod::Deflated } else { zip::CompressionMethod::Stored };
            z.start_file(*m, zip::write::SimpleFileOptions::default().compression_method(method)).unwrap();
            z.write_all(format!("data-{m}").as_bytes()).unwrap();
        }
        z.finish().unwrap();
    }

    /// The same tree run through `oslink.collect` and its import plan gave these.
    #[test]
    fn packs_match_oslink() {
        let r = tempdir("collect");
        for f in [
            "folderA/PackOne/Clean.wav",
            "folderA/PackOne/sub/Lead.wav",
            "folderA/PackOne/x y/Z.nam",
            "folderA/PackOne/.hidden.wav",
            "folderA/PackOne/x/Y.nam",
            "folderA/readme.txt",
            "direct/One.nam",
            "direct/Two.NAM",
            "direct/nested/three.wav",
            "single.wav",
            "other.txt",
        ] {
            file(&r, f);
        }
        zipf(&r, "folderA/PackTwo.zip", &["PackTwo/Cab 1.wav", "PackTwo/Cab 2.wav", "__MACOSX/PackTwo/._Cab 1.wav", "PackTwo/notes.txt"]);
        zipf(&r, "folderA/Flat.zip", &["A.nam", "dir/B.nam"]);
        zipf(&r, "folderA/Mixed.zip", &["Top/x.wav", "y.wav"]);
        zipf(&r, "folderA/PackOne/inner.zip", &["Inner/k.wav", "Inner/deeper/m.WAV"]);
        zipf(&r, "direct/pk.zip", &["Q/r.wav"]);
        let at = |x: &str| r.join(x).to_string_lossy().into_owned();
        let mut notes = Vec::new();
        let packs = collect(&[at("folderA"), at("direct"), at("single.wav"), at("other.txt")], &mut notes);
        assert_eq!(notes, ["other.txt: not a .nam / .wav file, a .zip or a folder"]);
        let root = format!("{}{}", r.to_string_lossy(), std::path::MAIN_SEPARATOR);
        let shown = |d: &str| d.replace(&root, "").replace('\\', "/");    // (Windows shows its own separators)
        let got: Vec<(String, Vec<(String, String)>)> =
            packs.iter().map(|p| (p.model.clone(), p.files.iter().map(|f| (shown(&f.display), f.rel.clone())).collect())).collect();
        let want: Vec<(&str, Vec<(&str, &str)>)> = vec![
            ("Flat", vec![("Flat.zip:A.nam", "A"), ("Flat.zip:dir/B.nam", "dir B")]),
            ("Mixed", vec![("Mixed.zip:Top/x.wav", "Top x"), ("Mixed.zip:y.wav", "y")]),
            ("Inner", vec![("inner.zip:Inner/deeper/m.WAV", "deeper m"), ("inner.zip:Inner/k.wav", "k")]),
            (
                "PackOne",
                vec![
                    ("folderA/PackOne/Clean.wav", "Clean"),
                    ("folderA/PackOne/sub/Lead.wav", "sub Lead"),
                    ("folderA/PackOne/x/Y.nam", "x Y"),
                    ("folderA/PackOne/x y/Z.nam", "x y Z"),
                ],
            ),
            ("PackTwo", vec![("PackTwo.zip:PackTwo/Cab 1.wav", "Cab 1"), ("PackTwo.zip:PackTwo/Cab 2.wav", "Cab 2")]),
            ("direct", vec![("direct/One.nam", "One"), ("direct/Two.NAM", "Two"), ("direct/nested/three.wav", "nested three")]),
            ("Q", vec![("pk.zip:Q/r.wav", "r")]),
            ("single", vec![("single.wav", "single")]),
        ];
        let want: Vec<(String, Vec<(String, String)>)> =
            want.into_iter().map(|(m, f)| (m.to_string(), f.into_iter().map(|(a, b)| (a.to_string(), b.to_string())).collect())).collect();
        assert_eq!(got, want);

        let names: Vec<(String, &str)> = plan(&packs).iter().map(|p| (p.name.clone(), if p.kind == Kind::Nam { "nam" } else { "ir" })).collect();
        let want = [
            ("Flat | A", "nam"),
            ("Flat | dir B", "nam"),
            ("Mixed | Top x", "ir"),
            ("Mixed | y", "ir"),
            ("Inner | deeper m", "ir"),
            ("Inner | k", "ir"),
            ("PackOne | Y", "nam"),
            ("PackOne | y Z", "nam"),
            ("PackOne | Clean", "ir"),
            ("PackOne | sub Lead", "ir"),
            ("PackTwo | 1", "ir"),
            ("PackTwo | 2", "ir"),
            ("direct | One", "nam"),
            ("direct | Two", "nam"),
            ("nested three", "ir"),
            ("r", "ir"),
            ("single", "ir"),
        ];
        assert_eq!(names, want.iter().map(|(a, b)| (a.to_string(), *b)).collect::<Vec<_>>());

        // zip members read back (deflated and stored)
        let p = &packs[4].files;
        assert_eq!(p[0].source.read().unwrap(), b"data-PackTwo/Cab 1.wav");
        assert_eq!(p[1].source.read().unwrap(), b"data-PackTwo/Cab 2.wav");

        // the preview: one already there, then the free slots; too few IR slots
        let mut ir = vec![None; 4];
        ir[1] = Some("Mixed | y".to_string());
        ir[3] = Some("x".to_string());
        let pv = preview(&[at("folderA/Mixed.zip"), at("folderA/PackTwo.zip")], &Renames::new(), &[], &ir);
        let acts: Vec<(&str, Option<usize>)> = pv.items.iter().map(|i| (i.action, i.slot)).collect();
        assert_eq!(acts, [("save", Some(0)), ("skip", Some(1)), ("save", Some(2)), ("full", None)]);
        assert_eq!(pv.notes, ["3 IR files to import, 2 free IR slots: the last 1 won't fit"]);
        // a name planned earlier in the same import is not "already on the pedal"
        let pv = preview(&[at("folderA/Mixed.zip"), at("folderA/Mixed.zip")], &Renames::new(), &[], &ir);
        let acts: Vec<(&str, Option<usize>, Option<usize>)> = pv.items.iter().map(|i| (i.action, i.slot, i.row)).collect();
        assert_eq!(acts, [("save", Some(0), None), ("skip", Some(1), None), ("dup", None, Some(1)), ("skip", Some(1), None)]);
        std::fs::remove_dir_all(r).unwrap();
    }
}
