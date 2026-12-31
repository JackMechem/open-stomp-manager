//! The effects library (github.com/JackMechem/open-stomp-effects): effects that don't come with the firmware, built
//! by the library's CI into module files and published with an index on GitHub Pages. The Modules page lists the
//! ones the pedal doesn't have (Available) and installs them as a picked .osfx file is installed, after checking the
//! download against the index's SHA-256.
//!
//! The channel follows the Manager's update channel (Settings > About), or the Modules page's own Library channel
//! (#79): Stable reads `stable/index.json` (the library's newest release tag), Beta `beta/index.json` (its main
//! branch). When neither can be reached, the copy of
//! the stable index and its files bundled with the Manager at build time is used (`effects/` in the app's resources,
//! made by `app/scripts/bundle-effects.mjs`; empty when the build had no network).
//!
//! The index (format 1, made by the library's tools/build_index.py): `{"format", "channel", "commit", "date",
//! "firmware_ref", "effects": [{"id", "name", "kind", "version", "author", "description", "knobs", "stereo", "size",
//! "cost", "cost_stereo", "sha256", "source_sha256", "format", "abi", "min_firmware", "min_build", "file", "url"}]}`.

use std::net::{IpAddr, Ipv4Addr};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use open_stomp_flash::sha256::{hex, sha256};
use serde::{Deserialize, Serialize};

use crate::fw_fx::{self, Module, Store};
use crate::update::Channel;

/// Where the library is published.
pub const SITE: &str = "https://jackmechem.github.io/open-stomp-effects";
/// The library's own page.
pub const REPO: &str = "https://github.com/JackMechem/open-stomp-effects";
/// The index formats this Manager reads.
const INDEX_FORMAT: u32 = 1;
/// An index is a few KB; a module file at most 32 KB (a place in the pedal's store).
const MAX_INDEX: u64 = 1 << 20;
const MAX_MODULE: u64 = 64 << 10;

/// One effect in the library, as the index lists it.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct Entry {
    pub id: String,
    pub name: String,
    /// "drive", "mod", "delay", "reverb" (os::Kind).
    pub kind: String,
    pub version: u16,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub knobs: Vec<String>,
    #[serde(default)]
    pub stereo: bool,
    pub size: u32,
    /// Instructions per 32-sample block (as a mono block), as the module file's header has it.
    #[serde(default)]
    pub cost: u32,
    #[serde(default)]
    pub cost_stereo: Option<u32>,
    pub sha256: String,
    /// The module file's format and ABI: the pedal takes only its own (`fxlist format= abi=`).
    pub format: u16,
    pub abi: u16,
    /// The first firmware release that loads it.
    #[serde(default)]
    pub min_firmware: Option<String>,
    pub file: String,
    #[serde(default)]
    pub url: Option<String>,
}

#[derive(Deserialize)]
struct IndexFile {
    format: u32,
    #[serde(default)]
    date: Option<String>,
    effects: Vec<serde_json::Value>,
}

/// A parsed index: the effects it lists that this Manager can use, newest version per id.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Index {
    pub date: Option<String>,
    pub effects: Vec<Entry>,
}

/// Read an index. Err: not an index, or one in a format this Manager doesn't read. Entries that don't make sense (a
/// bad id, SHA-256 or file name, a kind no block has) are left out.
pub fn parse_index(bytes: &[u8]) -> Result<Index, String> {
    let f: IndexFile = serde_json::from_slice(bytes).map_err(|e| format!("the library's index can't be read ({e})"))?;
    if f.format != INDEX_FORMAT {
        return Err(format!("the library's index is in format {}: this Manager reads format {INDEX_FORMAT}, update it", f.format));
    }
    let mut effects: Vec<Entry> = Vec::new();
    for v in f.effects {
        let Ok(e) = serde_json::from_value::<Entry>(v) else { continue };
        if !usable(&e) {
            continue;
        }
        match effects.iter_mut().find(|x| x.id == e.id) {
            Some(x) if x.version < e.version => *x = e,
            Some(_) => {}
            None => effects.push(e),
        }
    }
    effects.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.id.cmp(&b.id)));
    Ok(Index { date: f.date, effects })
}

fn usable(e: &Entry) -> bool {
    let file_ok = e.file.ends_with(".osfx")
        && !e.file.starts_with('.')
        && e.file.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "._-".contains(c));
    fw_fx::valid_id(&e.id)
        && block_kind(&e.kind) != 0
        && e.sha256.len() == 64
        && e.sha256.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
        && file_ok
        && e.size as u64 <= MAX_MODULE
        && e.version >= 1
        && !e.name.trim().is_empty()
}

/// The index's kind as the pedal numbers its blocks (fw_fx K_*); 0: none.
pub fn block_kind(kind: &str) -> u8 {
    match kind {
        "drive" => fw_fx::K_OD,
        "mod" => fw_fx::K_MOD,
        "delay" => fw_fx::K_DLY,
        "reverb" => fw_fx::K_REV,
        _ => 0,
    }
}

/// What the Modules page offers for an effect, against what is on the pedal.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Offer {
    /// Not on the pedal.
    Install,
    /// On the pedal in an older version.
    Update,
    /// On the pedal in this version or a newer one (not listed as available).
    Installed,
    /// Its module format or ABI isn't the one the pedal's firmware runs.
    NeedsFirmware,
}

/// The version of `id` installed on the pedal (not a factory module), if any.
pub fn installed_version(id: &str, modules: &[Module]) -> Option<u16> {
    modules.iter().filter(|m| m.place == "installed" && m.id == id).map(|m| m.ver.min(u16::MAX as u32) as u16).max()
}

pub fn offer(e: &Entry, modules: &[Module], store: Option<&Store>) -> Offer {
    let have = installed_version(&e.id, modules);
    // a factory module with this id: the library shouldn't have one (its ids aren't os.*); treat it as installed
    let factory = modules.iter().any(|m| m.place != "installed" && m.id == e.id);
    if have.is_some_and(|v| v >= e.version) || (have.is_none() && factory) {
        return Offer::Installed;
    }
    let format_ok = store.and_then(|s| s.format).is_none_or(|f| f == e.format as u32);
    let abi_ok = store.and_then(|s| s.abi).is_none_or(|a| a == e.abi as u32);
    if !format_ok || !abi_ok {
        return Offer::NeedsFirmware;
    }
    if have.is_some() { Offer::Update } else { Offer::Install }
}

/// Where the effects listed came from.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    /// The published index of the channel.
    Online,
    /// The copy bundled with the Manager (the stable index at build time).
    Bundled,
}

/// The library as the Modules page shows it.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LibraryView {
    pub source: Source,
    pub channel: Channel,
    /// When the index was made (its commit's date), if it says.
    pub date: Option<String>,
    /// Why the published index wasn't used (the bundled copy then is).
    pub error: Option<String>,
    pub effects: Vec<ViewEntry>,
    pub repo: &'static str,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ViewEntry {
    #[serde(flatten)]
    pub entry: Entry,
    /// As the pedal numbers kinds ([`fw_fx::K_OD`] ...).
    pub block: u8,
    pub offer: Offer,
    /// The version on the pedal, if installed.
    pub installed: Option<u16>,
}

/// The index read last: which channel, from where, and the URL relative file names are read against.
#[derive(Clone)]
struct Loaded {
    channel: Channel,
    source: Source,
    base: String,
    index: Index,
    error: Option<String>,
}

static LAST: Mutex<Option<Loaded>> = Mutex::new(None);

/// `STOMP_EFFECTS_URL=<url>` (debug builds): the library from another server (its `stable/` and `beta/`).
fn site() -> String {
    match std::env::var("STOMP_EFFECTS_URL") {
        Ok(url) if cfg!(debug_assertions) => url.trim_end_matches('/').to_string(),
        _ => SITE.into(),
    }
}

/// The folder of a channel's index (ends in `/`).
pub fn channel_base(site: &str, channel: Channel) -> String {
    format!("{}/{}/", site.trim_end_matches('/'), if channel == Channel::Beta { "beta" } else { "stable" })
}

/// An entry's download: its `url` when it is a full one on this site (or any https URL), else its file next to the
/// index.
pub fn file_url(base: &str, e: &Entry) -> String {
    match &e.url {
        Some(u) if u.starts_with("https://") || (cfg!(debug_assertions) && u.starts_with("http://")) => u.clone(),
        _ => format!("{base}{}", e.file),
    }
}

/// One try. Err((why, again)): `again` when the connection failed or broke off, which another try may get past; not
/// when the library answered with an error, sent too much, or took too long.
async fn get_once(c: &reqwest::Client, url: &str, max: u64) -> Result<Vec<u8>, (String, bool)> {
    let again = |e: &reqwest::Error| !e.is_timeout();
    let r = c.get(url).send().await.map_err(|e| (format!("couldn't reach the effects library ({e})"), again(&e)))?;
    if !r.status().is_success() {
        return Err((format!("the effects library answered {}", r.status()), false));
    }
    if r.content_length().is_some_and(|n| n > max) {
        return Err(("the effects library sent a file far too big".into(), false));
    }
    let b = r.bytes().await.map_err(|e| (format!("the download broke off ({e})"), again(&e)))?;
    if b.len() as u64 > max {
        return Err(("the effects library sent a file far too big".into(), false));
    }
    Ok(b.to_vec())
}

/// `url`, tried up to three times: as the system connects, then over IPv4 only, then as the system connects again.
/// The library is on GitHub Pages, which has IPv6 addresses, and on some networks about half the IPv6 connections
/// to it are reset right after connecting (issue #50). A browser quietly tries again; so does this.
async fn get(url: &str, max: u64) -> Result<Vec<u8>, String> {
    let mut why = String::new();
    for ipv4 in [false, true, false] {
        match get_once(&client(ipv4)?, url, max).await {
            Ok(b) => return Ok(b),
            Err((e, true)) => why = e,
            Err((e, false)) => return Err(e),
        }
    }
    Err(why)
}

/// As fw_release's client, with shorter waits: the library is small, and an offline copy is at hand. `ipv4`: connect
/// over IPv4 only.
fn client(ipv4: bool) -> Result<reqwest::Client, String> {
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        let _ = rustls::crypto::ring::default_provider().install_default();
    }
    let mut b = reqwest::Client::builder()
        .user_agent(concat!("open-stomp-manager/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(20));
    if ipv4 {
        b = b.local_address(IpAddr::V4(Ipv4Addr::UNSPECIFIED));
    }
    b.build().map_err(|e| e.to_string())
}

fn read_bundled(dir: &Path) -> Result<Index, String> {
    let b = std::fs::read(dir.join("index.json")).map_err(|_| "this copy of the Manager has no offline copy of the library".to_string())?;
    parse_index(&b)
}

async fn load(channel: Channel, bundle: &Path) -> Loaded {
    let base = channel_base(&site(), channel);
    let online = async { parse_index(&get(&format!("{base}index.json"), MAX_INDEX).await?) }.await;
    match online {
        Ok(index) => Loaded { channel, source: Source::Online, base, index, error: None },
        Err(e) => {
            let index = read_bundled(bundle).unwrap_or_default();
            Loaded { channel, source: Source::Bundled, base: String::new(), index, error: Some(e) }
        }
    }
}

/// The library for the Modules page: read again when asked (`refresh`), when the channel changed or when it wasn't
/// read yet; each effect with what installing it would do on the pedal (`modules`, `store`).
pub async fn library(channel: Channel, refresh: bool, bundle: &Path, modules: &[Module], store: Option<&Store>) -> LibraryView {
    let cached = LAST.lock().expect("library lock").clone().filter(|l| !refresh && l.channel == channel);
    let l = match cached {
        Some(l) => l,
        None => {
            let l = load(channel, bundle).await;
            *LAST.lock().expect("library lock") = Some(l.clone());
            l
        }
    };
    view(&l, modules, store)
}

fn view(l: &Loaded, modules: &[Module], store: Option<&Store>) -> LibraryView {
    LibraryView {
        source: l.source,
        channel: l.channel,
        date: l.index.date.clone(),
        error: l.error.clone(),
        effects: l
            .index
            .effects
            .iter()
            .map(|e| ViewEntry {
                block: block_kind(&e.kind),
                offer: offer(e, modules, store),
                installed: installed_version(&e.id, modules),
                entry: e.clone(),
            })
            .collect(),
        repo: REPO,
    }
}

/// The module file is the library's: its SHA-256, and a module of that id and version.
pub fn verify(bytes: &[u8], e: &Entry) -> Result<fw_fx::FileInfo, String> {
    if hex(&sha256(bytes)) != e.sha256 {
        return Err(format!("the download of {} doesn't match the library's SHA-256", e.name));
    }
    let info = fw_fx::inspect(bytes).map_err(|err| format!("{}: {err}", e.file))?;
    if info.id != e.id || info.version != e.version {
        return Err(format!("{} holds {} version {}, not {} version {}", e.file, info.id, info.version, e.id, e.version));
    }
    Ok(info)
}

/// A library effect ready to install: the file saved in `dir` and what it is.
#[derive(Serialize, Clone, Debug)]
pub struct Fetched {
    pub path: String,
    pub file: fw_fx::FileInfo,
}

/// Get the module file of `id` from where the library was read last (the bundled copy as a fallback when it has the
/// same file), check it, and save it in `dir` for the install job.
pub async fn fetch(id: &str, bundle: &Path, dir: &Path) -> Result<Fetched, String> {
    let l = LAST.lock().expect("library lock").clone().ok_or("the effects library wasn't read yet")?;
    let e = l.index.effects.iter().find(|e| e.id == id).cloned().ok_or_else(|| format!("{id} isn't in the effects library"))?;
    let from_bundle = || -> Result<Vec<u8>, String> {
        let b = read_bundled(bundle)?;
        let same = b.effects.iter().find(|x| x.id == e.id && x.sha256 == e.sha256).ok_or("not in the offline copy")?;
        std::fs::read(bundle.join(&same.file)).map_err(|err| format!("{}: {err}", same.file))
    };
    let bytes = match l.source {
        Source::Bundled => from_bundle()?,
        Source::Online => {
            let got = get(&file_url(&l.base, &e), MAX_MODULE).await;
            match got {
                Ok(b) => b,
                Err(err) => from_bundle().map_err(|_| err)?,
            }
        }
    };
    let file = verify(&bytes, &e)?;
    std::fs::create_dir_all(dir).map_err(|err| format!("couldn't make {}: {err}", dir.display()))?;
    let path: PathBuf = dir.join(&e.file);
    std::fs::write(&path, &bytes).map_err(|err| format!("couldn't save {}: {err}", path.display()))?;
    Ok(Fetched { path: path.to_string_lossy().into_owned(), file })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The published index, read 20 times in a row (issue #50: on some networks half the IPv6 connections to GitHub
    /// Pages are reset). Needs the network: `cargo test -- --ignored live_index`.
    #[test]
    #[ignore]
    fn live_index_every_time() {
        let url = format!("{}index.json", channel_base(SITE, Channel::Stable));
        for i in 0..20 {
            let got = tauri::async_runtime::block_on(get(&url, MAX_INDEX));
            assert!(got.is_ok_and(|b| parse_index(&b).is_ok()), "try {i} failed");
        }
    }
    use crate::fw_fx::tests::file;

    const SHA: &str = "ca3f79195092b5792d9b1bf2661bcf95746a96d3c05a03436584c6c0a2ee243d";

    fn entry_json(id: &str, version: u16, kind: &str) -> String {
        format!(
            r#"{{"id": "{id}", "name": "{id}", "kind": "{kind}", "version": {version}, "author": "Open Stomp",
                "description": "A test.", "knobs": ["A"], "stereo": false, "size": 4476, "cost": 2690,
                "cost_stereo": null, "sha256": "{SHA}", "source_sha256": "{SHA}", "format": 2, "abi": 2,
                "min_firmware": "1.1.0-beta.1", "min_build": 82, "file": "{id}-{version}.osfx",
                "url": "https://jackmechem.github.io/open-stomp-effects/beta/{id}-{version}.osfx"}}"#
        )
    }

    fn index(entries: &[String]) -> Vec<u8> {
        format!(r#"{{"format": 1, "channel": "beta", "commit": "abc", "date": "2026-12-12T14:32:32-08:00", "firmware_ref": "v1.1.0-beta.2", "effects": [{}]}}"#, entries.join(","))
            .into_bytes()
    }

    fn module(id: &str, ver: u32, place: &str) -> Module {
        Module {
            i: 0,
            num: fw_fx::number(id),
            val: fw_fx::number(id),
            kind: fw_fx::K_OD,
            flags: 0,
            ver,
            place: place.into(),
            size: 4000,
            cost: 2000,
            id: id.into(),
            name: id.into(),
            author: String::new(),
            knobs: vec![],
        }
    }

    fn store(format: Option<u32>, abi: Option<u32>) -> Store {
        Store { count: 30, used: 1, places: 63, free: None, max: Some(32704), format, abi, big: None }
    }

    #[test]
    fn an_index() {
        let i = parse_index(&index(&[entry_json("lib.ring-modulator", 1, "mod"), entry_json("lib.bit-crusher", 2, "drive")])).unwrap();
        assert_eq!(i.date.as_deref(), Some("2026-12-12T14:32:32-08:00"));
        assert_eq!(i.effects.len(), 2);
        let b = &i.effects[0];
        assert_eq!((b.id.as_str(), b.version, b.kind.as_str(), b.format, b.abi), ("lib.bit-crusher", 2, "drive", 2, 2));
        assert_eq!((b.size, b.cost, b.cost_stereo, b.stereo), (4476, 2690, None, false));
        assert_eq!(b.min_firmware.as_deref(), Some("1.1.0-beta.1"));
        assert_eq!(block_kind(&i.effects[1].kind), fw_fx::K_MOD);
        // an empty one (the stable channel before its first release)
        assert_eq!(parse_index(&index(&[])).unwrap().effects, vec![]);
    }

    #[test]
    fn indexes_and_entries_left_out() {
        assert!(parse_index(b"<html>404</html>").is_err());
        assert!(parse_index(br#"{"format": 2, "effects": []}"#).unwrap_err().contains("format 2"));
        assert!(parse_index(br#"{"effects": []}"#).is_err(), "no format");
        let bad = [
            entry_json("Bad Id", 1, "drive"),
            entry_json("lib.other", 1, "other"),
            entry_json("lib.zero", 0, "drive"),
            entry_json("lib.sha", 1, "drive").replace(SHA, "1234"),
            entry_json("lib.upper", 1, "drive").replace(SHA, &SHA.to_uppercase()),
            entry_json("lib.path", 1, "drive").replace("lib.path-1.osfx", "../evil.osfx"),
            entry_json("lib.big", 1, "drive").replace("4476", "900000"),
            r#"{"id": "lib.missing"}"#.to_string(),
            entry_json("lib.good", 1, "reverb"),
        ];
        let i = parse_index(&index(&bad)).unwrap();
        assert_eq!(i.effects.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["lib.good"]);
        // the same id twice: the newer version
        let i = parse_index(&index(&[entry_json("lib.x", 1, "drive"), entry_json("lib.x", 3, "drive"), entry_json("lib.x", 2, "drive")])).unwrap();
        assert_eq!((i.effects.len(), i.effects[0].version), (1, 3));
        // fields it doesn't know are fine
        let extra = entry_json("lib.y", 1, "delay").replace(r#""knobs""#, r#""future": {"a": 1}, "knobs""#);
        assert_eq!(parse_index(&index(&[extra])).unwrap().effects.len(), 1);
    }

    #[test]
    fn versions_against_the_pedal() {
        let e = parse_index(&index(&[entry_json("lib.bit-crusher", 2, "drive")])).unwrap().effects.remove(0);
        let s = store(Some(2), Some(2));
        assert_eq!(offer(&e, &[], Some(&s)), Offer::Install);
        assert_eq!(offer(&e, &[module("os.drive", 1, "factory")], Some(&s)), Offer::Install);
        assert_eq!(offer(&e, &[module("lib.bit-crusher", 1, "installed")], Some(&s)), Offer::Update);
        assert_eq!(offer(&e, &[module("lib.bit-crusher", 2, "installed")], Some(&s)), Offer::Installed);
        assert_eq!(offer(&e, &[module("lib.bit-crusher", 5, "installed")], Some(&s)), Offer::Installed, "newer on the pedal");
        assert_eq!(installed_version("lib.bit-crusher", &[module("lib.bit-crusher", 1, "installed")]), Some(1));
        assert_eq!(installed_version("lib.bit-crusher", &[module("lib.bit-crusher", 1, "hidden")]), None);
        // a firmware that runs another module format or ABI can't take it (an update too); unknown: assumed fine
        assert_eq!(offer(&e, &[], Some(&store(Some(3), Some(3)))), Offer::NeedsFirmware);
        assert_eq!(offer(&e, &[module("lib.bit-crusher", 1, "installed")], Some(&store(Some(2), Some(1)))), Offer::NeedsFirmware);
        assert_eq!(offer(&e, &[], Some(&store(None, None))), Offer::Install);
        assert_eq!(offer(&e, &[], None), Offer::Install);
        assert_eq!(offer(&e, &[module("lib.bit-crusher", 2, "installed")], Some(&store(Some(3), Some(3)))), Offer::Installed);
    }

    #[test]
    fn urls() {
        assert_eq!(channel_base("https://x.io/fx/", Channel::Beta), "https://x.io/fx/beta/");
        assert_eq!(channel_base("https://x.io/fx", Channel::Stable), "https://x.io/fx/stable/");
        let mut e = parse_index(&index(&[entry_json("lib.a", 1, "drive")])).unwrap().effects.remove(0);
        assert_eq!(file_url("https://x.io/fx/beta/", &e), "https://jackmechem.github.io/open-stomp-effects/beta/lib.a-1.osfx");
        e.url = None;
        assert_eq!(file_url("https://x.io/fx/beta/", &e), "https://x.io/fx/beta/lib.a-1.osfx");
        e.url = Some("lib.a-1.osfx".into());
        assert_eq!(file_url("https://x.io/fx/stable/", &e), "https://x.io/fx/stable/lib.a-1.osfx");
    }

    #[test]
    fn downloads_checked() {
        let f = file("lib.fuzz", "Fuzz", 0, 2, 0, &[], 200);
        let e = Entry {
            id: "lib.fuzz".into(),
            name: "Fuzz".into(),
            kind: "drive".into(),
            version: 2,
            author: "jane".into(),
            description: String::new(),
            knobs: vec![],
            stereo: false,
            size: f.len() as u32,
            cost: 5400,
            cost_stereo: None,
            sha256: hex(&sha256(&f)),
            format: 2,
            abi: 2,
            min_firmware: None,
            file: "lib.fuzz-2.osfx".into(),
            url: None,
        };
        assert_eq!(verify(&f, &e).unwrap().id, "lib.fuzz");
        let mut bad = f.clone();
        bad[200] ^= 1;
        assert!(verify(&bad, &e).unwrap_err().contains("SHA-256"));
        // the right SHA-256 but another module (an index that lists the wrong file)
        let other = file("lib.other", "Other", 0, 2, 0, &[], 200);
        let wrong = Entry { sha256: hex(&sha256(&other)), ..e.clone() };
        assert!(verify(&other, &wrong).unwrap_err().contains("not lib.fuzz"));
        let older = file("lib.fuzz", "Fuzz", 0, 1, 0, &[], 200);
        assert!(verify(&older, &Entry { sha256: hex(&sha256(&older)), ..e }).unwrap_err().contains("version 1"));
    }

    #[test]
    fn the_bundled_copy() {
        let dir = std::env::temp_dir().join(format!("fx-library-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(read_bundled(&dir).unwrap_err().contains("no offline copy"));
        std::fs::write(dir.join("index.json"), index(&[entry_json("lib.a", 1, "drive")])).unwrap();
        assert_eq!(read_bundled(&dir).unwrap().effects.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
