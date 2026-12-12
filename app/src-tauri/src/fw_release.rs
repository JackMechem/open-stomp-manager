//! The newest Open Stomp firmware releases (github.com/JackMechem/open-stomp-firmware): the newest stable release and,
//! when there is a newer one, the newest beta (a pre-release, tag `vX.Y.Z-beta.N`). Looked up at startup; the stable
//! one is downloaded into the Firmware folder when a pedal runs an older one or the Install page is open, a beta only
//! when asked. Neither is installed from here: installing stays the Install page's, step by step, with the pedal put
//! into update mode by hand.
//!
//! A release holds `open-stomp-<version>.bin` and `<file>.sha256`, and from 1.0.1 on also `open-stomp-<version>.json`
//! (`{"version", "build", "file", "sha256", "minManager", "recommendedManager"}`, made by the firmware's release
//! workflow; `<version>` is the tag's, `1.1.0-beta.1` for a beta). A download must match the published SHA-256 and be
//! an Open Stomp update file of that version (a beta's file holds the version without its suffix, `1.1.0 build 82`).
//! (The SHA-256 comes from the same release, so it catches a damaged download, not a forged release: signed releases
//! will.)
//!
//! `minManager` is the oldest Manager that can install the file at all: older ones refuse. `recommendedManager` is the
//! one that supports everything in it: older ones install it with a warning that some features may not work.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use open_stomp_flash::dfu::DfuFile;
use open_stomp_flash::gate;
use open_stomp_flash::sha256::{hex, sha256};
use serde::{Deserialize, Serialize};

pub const RELEASES: &str = "https://github.com/JackMechem/open-stomp-firmware/releases";
const LIST: &str = "https://api.github.com/repos/JackMechem/open-stomp-firmware/releases?per_page=30";
/// An update file is under 1 MB; anything much bigger isn't one.
const MAX_FILE: u64 = 4 << 20;

/// A release, as the Manager shows it.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    /// "1.0.0", or "1.1.0-beta.1" for a beta
    pub version: String,
    /// A pre-release.
    pub beta: bool,
    /// From the release's manifest; None for releases without one (1.0.0).
    pub build: Option<u32>,
    /// The release page.
    pub url: String,
    /// The update file's name, as it is saved in the Firmware folder.
    pub file: String,
    pub size: u64,
    /// The oldest Manager that can install it (the manifest's `minManager`); None: any.
    pub min_manager: Option<String>,
    /// This Manager is new enough to install it.
    pub supported: bool,
    /// The Manager that supports everything in it (the manifest's `recommendedManager`); None: any.
    pub recommended_manager: Option<String>,
    /// This Manager is older than that: some of its features may not work.
    pub behind: bool,
    #[serde(skip)]
    download: String,
    #[serde(skip)]
    sha: Sha,
}

#[derive(Clone, Debug, PartialEq)]
enum Sha {
    /// From the manifest.
    Known(String),
    /// The `.sha256` asset to fetch.
    At(String),
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    size: u64,
    browser_download_url: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    version: String,
    build: Option<u32>,
    file: Option<String>,
    sha256: Option<String>,
    min_manager: Option<String>,
    #[serde(default)]
    recommended_manager: Option<String>,
}

/// The newest stable release and, when newer, the newest beta.
#[derive(Serialize, Clone, Debug, PartialEq, Default)]
pub struct Releases {
    pub stable: Option<Release>,
    pub beta: Option<Release>,
}

/// The last releases found (`download` takes them from here).
static LAST: Mutex<Option<Releases>> = Mutex::new(None);

fn manager_version() -> semver::Version {
    semver::Version::parse(env!("CARGO_PKG_VERSION")).expect("the package version is semver")
}

pub(crate) fn client() -> Result<reqwest::Client, String> {
    // (reqwest is built without a crypto provider, as the updater uses it: install the same one it does)
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        let _ = rustls::crypto::ring::default_provider().install_default();
    }
    reqwest::Client::builder()
        .user_agent(concat!("open-stomp-manager/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| e.to_string())
}

async fn get(client: &reqwest::Client, url: &str, max: u64) -> Result<Vec<u8>, String> {
    let r = client
        .get(url)
        .header("Accept", "application/vnd.github+json, application/octet-stream")
        .send()
        .await
        .map_err(|e| format!("couldn't reach GitHub ({e})"))?;
    if !r.status().is_success() {
        return Err(format!("GitHub answered {}", r.status()));
    }
    if r.content_length().is_some_and(|n| n > max) {
        return Err("the file is far too big to be an update file".into());
    }
    let b = r.bytes().await.map_err(|e| format!("the download broke off ({e})"))?;
    if b.len() as u64 > max {
        return Err("the file is far too big to be an update file".into());
    }
    Ok(b.to_vec())
}

/// The newest published stable release, and the newest published beta when it is newer than that.
fn pick(list: &[GhRelease]) -> (Option<&GhRelease>, Option<&GhRelease>) {
    let ver = |g: &GhRelease| semver::Version::parse(g.tag_name.trim_start_matches('v')).ok();
    let newest = |beta: bool| {
        list.iter()
            .filter(|g| !g.draft && g.prerelease == beta)
            .filter_map(|g| Some((ver(g)?, g)))
            .max_by(|a, b| a.0.cmp(&b.0))
    };
    let stable = newest(false);
    let beta = newest(true).filter(|(v, _)| stable.as_ref().is_none_or(|(s, _)| v > s));
    (stable.map(|x| x.1), beta.map(|x| x.1))
}

async fn release(c: &reqwest::Client, gh: &GhRelease) -> Result<Release, String> {
    let manifest = match gh.assets.iter().find(|a| a.name == manifest_name(&gh.tag_name)) {
        Some(a) => Some(
            serde_json::from_slice::<Manifest>(&get(c, &a.browser_download_url, 64 << 10).await?)
                .map_err(|e| format!("the release's manifest can't be read ({e})"))?,
        ),
        None => None,
    };
    parse(gh, manifest.as_ref(), &manager_version())
}

/// Look up the newest stable release and the newest beta. A beta that can't be used is left out (the stable one
/// still shows); no usable stable release is an error.
pub async fn check() -> Result<Releases, String> {
    let c = client()?;
    let list: Vec<GhRelease> =
        serde_json::from_slice(&get(&c, &list_url(), 4 << 20).await?).map_err(|e| format!("GitHub's answer can't be read ({e})"))?;
    let (s, b) = pick(&list);
    let stable = release(&c, s.ok_or("there is no Open Stomp release yet")?).await?;
    let beta = match b {
        Some(b) => release(&c, b).await.ok(),
        None => None,
    };
    let r = Releases { stable: Some(stable), beta };
    *LAST.lock().expect("release lock") = Some(r.clone());
    Ok(r)
}

/// `STOMP_FIRMWARE_API=<url>` (debug builds) asks another server, as the release list answers.
fn list_url() -> String {
    match std::env::var("STOMP_FIRMWARE_API") {
        Ok(url) if cfg!(debug_assertions) => url,
        _ => LIST.into(),
    }
}

fn manifest_name(tag: &str) -> String {
    format!("open-stomp-{}.json", tag.trim_start_matches('v'))
}

fn parse(gh: &GhRelease, manifest: Option<&Manifest>, manager: &semver::Version) -> Result<Release, String> {
    if gh.draft {
        return Err("the newest release isn't published yet".into());
    }
    let version = gh.tag_name.trim_start_matches('v').to_string();
    semver::Version::parse(&version).map_err(|_| format!("the newest release's tag ({}) isn't a version", gh.tag_name))?;
    if let Some(m) = manifest
        && m.version != version
    {
        return Err(format!("the release's manifest is for {}, not {version}", m.version));
    }
    let file = manifest.and_then(|m| m.file.clone()).unwrap_or_else(|| format!("open-stomp-{version}.bin"));
    if file.is_empty() || !file.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c)) || file.starts_with('.') || !file.ends_with(".bin") {
        return Err(format!("the release's file name ({file}) isn't one the Manager saves"));
    }
    let asset = gh.assets.iter().find(|a| a.name == file).ok_or_else(|| format!("the release {version} has no {file}"))?;
    let sha = match manifest.and_then(|m| m.sha256.clone()) {
        Some(s) => Sha::Known(s.to_ascii_lowercase()),
        None => Sha::At(
            gh.assets
                .iter()
                .find(|a| a.name == format!("{file}.sha256"))
                .ok_or_else(|| format!("the release {version} publishes no SHA-256 for {file}"))?
                .browser_download_url
                .clone(),
        ),
    };
    let min_manager = manifest.and_then(|m| m.min_manager.clone());
    let supported = match &min_manager {
        None => true,
        Some(m) => semver::Version::parse(m).is_ok_and(|m| *manager >= m),
    };
    let recommended_manager = manifest.and_then(|m| m.recommended_manager.clone());
    let behind = recommended_manager.as_deref().and_then(|m| semver::Version::parse(m).ok()).is_some_and(|m| *manager < m);
    Ok(Release {
        beta: gh.prerelease,
        recommended_manager,
        behind,
        version,
        build: manifest.and_then(|m| m.build),
        url: gh.html_url.clone(),
        file,
        size: asset.size,
        min_manager,
        supported,
        download: asset.browser_download_url.clone(),
        sha,
    })
}

/// `sha256sum`'s line ("<hex>  <name>"): the hex.
fn sha_of_line(text: &str) -> Option<String> {
    let h = text.split_whitespace().next()?.to_ascii_lowercase();
    (h.len() == 64 && h.chars().all(|c| c.is_ascii_hexdigit())).then_some(h)
}

/// The download is the release's file: its SHA-256, and an Open Stomp update file of that version (and build, when
/// the release says).
fn verify(bytes: &[u8], r: &Release, sha: &str) -> Result<(), String> {
    if hex(&sha256(bytes)) != sha {
        return Err("the download doesn't match the release's SHA-256".into());
    }
    let f = DfuFile::parse(bytes.to_vec()).map_err(|_| "the download isn't an update file".to_string())?;
    let img = f.image();
    if img.len() < 64 || &img[28..32] != b"OSFW" {
        return Err("the download isn't an Open Stomp update file".into());
    }
    let inside = gate::app_version(&img).unwrap_or_default();
    // (a beta's file holds the version without its suffix)
    let plain = r.version.split('-').next().unwrap_or(&r.version);
    let ok = match r.build {
        Some(b) => inside == format!("{plain} build {b}"),
        None => inside.starts_with(&format!("{plain} build ")),
    };
    if !ok {
        return Err(format!("the download holds {inside}, not {}", r.version));
    }
    Ok(())
}

/// Download a release found by the last `check` (the stable one, or the beta) into `dir` (made if missing) and return
/// the file's path. A file of that name already there with the right SHA-256 is kept as it is.
pub async fn download(dir: &Path, beta: bool) -> Result<PathBuf, String> {
    let last = LAST.lock().expect("release lock").clone().ok_or("no release looked up yet")?;
    let r = if beta { last.beta } else { last.stable }.ok_or("no such release")?;
    if !r.supported {
        return Err(format!(
            "Open Stomp {} needs Open Stomp Manager {} or newer: update the Manager first",
            r.version,
            r.min_manager.as_deref().unwrap_or("?")
        ));
    }
    let c = client()?;
    let sha = match &r.sha {
        Sha::Known(s) => s.clone(),
        Sha::At(url) => sha_of_line(&String::from_utf8_lossy(&get(&c, url, 4096).await?)).ok_or("the release's SHA-256 file can't be read")?,
    };
    let path = dir.join(&r.file);
    if fs::read(&path).is_ok_and(|b| hex(&sha256(&b)) == sha) {
        return Ok(path);
    }
    let bytes = get(&c, &r.download, MAX_FILE).await?;
    verify(&bytes, &r, &sha)?;
    fs::create_dir_all(dir).map_err(|e| format!("couldn't make {}: {e}", dir.display()))?;
    // written beside it first (a hidden name the Install page skips), then put in place whole
    let part = dir.join(format!(".{}.part", r.file));
    fs::write(&part, &bytes).and_then(|_| fs::rename(&part, &path)).map_err(|e| {
        let _ = fs::remove_file(&part);
        format!("couldn't save {}: {e}", path.display())
    })?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gh(tag: &str, assets: &[&str]) -> GhRelease {
        GhRelease {
            tag_name: tag.into(),
            html_url: format!("{RELEASES}/tag/{tag}"),
            draft: false,
            prerelease: false,
            assets: assets
                .iter()
                .map(|n| GhAsset { name: (*n).into(), size: 831377, browser_download_url: format!("https://example.invalid/{n}") })
                .collect(),
        }
    }

    fn v(s: &str) -> semver::Version {
        semver::Version::parse(s).unwrap()
    }

    #[test]
    fn a_release_without_a_manifest_uses_its_sha256_file() {
        let r = parse(&gh("v1.0.0", &["open-stomp-1.0.0.bin", "open-stomp-1.0.0.bin.sha256"]), None, &v("0.11.0")).unwrap();
        assert_eq!((r.version.as_str(), r.build, r.file.as_str(), r.supported), ("1.0.0", None, "open-stomp-1.0.0.bin", true));
        assert_eq!(r.sha, Sha::At("https://example.invalid/open-stomp-1.0.0.bin.sha256".into()));
        assert_eq!(r.url, format!("{RELEASES}/tag/v1.0.0"));
    }

    #[test]
    fn the_manifest_gives_build_sha_and_the_oldest_manager() {
        let g = gh("v1.1.0", &["open-stomp-1.1.0.bin", "open-stomp-1.1.0.bin.sha256", "open-stomp-1.1.0.json"]);
        let m = Manifest { version: "1.1.0".into(), build: Some(75), file: None, sha256: Some("AB".repeat(32)), min_manager: Some("0.12.0".into()), recommended_manager: None };
        let r = parse(&g, Some(&m), &v("0.11.3")).unwrap();
        assert_eq!((r.build, r.supported, r.min_manager.as_deref()), (Some(75), false, Some("0.12.0")));
        assert_eq!(r.sha, Sha::Known("ab".repeat(32)));
        assert!(parse(&g, Some(&m), &v("0.12.0")).unwrap().supported);
        let other = Manifest { version: "1.0.9".into(), ..m };
        assert!(parse(&g, Some(&other), &v("0.12.0")).is_err());
    }

    #[test]
    fn releases_that_cant_be_used_are_refused() {
        let none = |g: GhRelease| parse(&g, None, &v("1.0.0")).is_err();
        assert!(none(gh("v1.0.0", &["open-stomp-1.0.0.bin"])), "no SHA-256");
        assert!(none(gh("v1.0.0", &["other.bin", "other.bin.sha256"])), "no update file");
        assert!(none(gh("latest", &["open-stomp-latest.bin", "open-stomp-latest.bin.sha256"])), "not a version");
        assert!(none(GhRelease { draft: true, ..gh("v1.0.0", &["open-stomp-1.0.0.bin", "open-stomp-1.0.0.bin.sha256"]) }));
        let g = gh("v1.0.0", &["../x.bin", "../x.bin.sha256"]);
        let m = Manifest { version: "1.0.0".into(), build: None, file: Some("../x.bin".into()), sha256: None, min_manager: None, recommended_manager: None };
        assert!(parse(&g, Some(&m), &v("1.0.0")).is_err(), "a name that leaves the folder");
    }

    #[test]
    fn the_newest_stable_release_and_a_newer_beta() {
        let pre = |tag: &str| GhRelease { prerelease: true, ..gh(tag, &[]) };
        let draft = |tag: &str| GhRelease { draft: true, ..gh(tag, &[]) };
        let tags = |p: (Option<&GhRelease>, Option<&GhRelease>)| (p.0.map(|g| g.tag_name.clone()), p.1.map(|g| g.tag_name.clone()));
        let s = |t: &str| Some(t.to_string());
        // GitHub lists newest first, but don't rely on it
        let list = [gh("v1.0.1", &[]), pre("v1.1.0-beta.2"), gh("v1.0.0", &[]), pre("v1.1.0-beta.1"), draft("v1.1.0")];
        assert_eq!(tags(pick(&list)), (s("v1.0.1"), s("v1.1.0-beta.2")));
        // the release after the betas: no beta to show
        let list = [gh("v1.1.0", &[]), pre("v1.1.0-beta.2"), gh("v1.0.1", &[])];
        assert_eq!(tags(pick(&list)), (s("v1.1.0"), None));
        assert_eq!(tags(pick(&[pre("v1.1.0-beta.1")])), (None, s("v1.1.0-beta.1")));
    }

    #[test]
    fn a_beta_and_the_manager_it_was_made_for() {
        let g = GhRelease { prerelease: true, ..gh("v1.1.0-beta.1", &["open-stomp-1.1.0-beta.1.bin", "open-stomp-1.1.0-beta.1.json"]) };
        let m = Manifest {
            version: "1.1.0-beta.1".into(),
            build: Some(82),
            file: Some("open-stomp-1.1.0-beta.1.bin".into()),
            sha256: Some("ab".repeat(32)),
            min_manager: Some("0.11.0".into()),
            recommended_manager: Some("0.12.0".into()),
        };
        let r = parse(&g, Some(&m), &v("0.11.0")).unwrap();
        assert_eq!((r.beta, r.supported, r.behind), (true, true, true), "installs, with a warning");
        let r = parse(&g, Some(&m), &v("0.12.0")).unwrap();
        assert_eq!((r.version.as_str(), r.file.as_str(), r.behind), ("1.1.0-beta.1", "open-stomp-1.1.0-beta.1.bin", false));
        assert!(!parse(&gh("v1.0.1", &["open-stomp-1.0.1.bin", "open-stomp-1.0.1.bin.sha256"]), None, &v("0.11.0")).unwrap().behind);
    }

    #[test]
    fn sha256sum_lines() {
        let h = "e3fd928e82e4073f941d9b51bfe49809860907fe7e3abf8213499584e9379ac6";
        assert_eq!(sha_of_line(&format!("{h}  open-stomp-1.0.0.bin\n")).as_deref(), Some(h));
        assert_eq!(sha_of_line(&h.to_uppercase()).as_deref(), Some(h));
        assert_eq!(sha_of_line("not a hash"), None);
        assert_eq!(sha_of_line(""), None);
    }

    #[test]
    fn a_download_must_be_the_release_s_file() {
        let r = parse(&gh("v1.0.0", &["open-stomp-1.0.0.bin", "open-stomp-1.0.0.bin.sha256"]), None, &v("0.11.0")).unwrap();
        let junk = b"NUX DFU\x02 not really an update file".to_vec();
        let sha = hex(&sha256(&junk));
        assert!(verify(&junk, &r, &"0".repeat(64)).unwrap_err().contains("SHA-256"));
        assert!(verify(&junk, &r, &sha).is_err());
        // an Open Stomp app (OSFW at word 7, the version in words 10 / 13), as install.rs's tests build one
        let os = |ver: u32, build: u32| {
            let mut w = vec![0xFFu8; 0xC0000];
            for at in [0, 0x40000] {
                w[at + 28..at + 32].copy_from_slice(b"OSFW");
                w[at + 40..at + 44].copy_from_slice(&ver.to_le_bytes());
                w[at + 44..at + 48].copy_from_slice(&0x0000_0123u32.to_le_bytes());
                w[at + 52..at + 56].copy_from_slice(&build.to_le_bytes());
            }
            open_stomp_flash::dfu::build_file(&w, b"")
        };
        let good = os(0x0001_0000, 71);
        assert_eq!(verify(&good, &r, &hex(&sha256(&good))), Ok(()));
        let older = os(0x0000_0900, 70);
        assert!(verify(&older, &r, &hex(&sha256(&older))).unwrap_err().contains("0.9.0 build 70"));
        let with_build = Release { build: Some(72), ..r.clone() };
        assert!(verify(&good, &with_build, &hex(&sha256(&good))).is_err(), "the build the manifest names");
        // a beta's file holds the version without the suffix
        let beta = Release { version: "1.1.0-beta.1".into(), build: Some(82), beta: true, ..r };
        let b82 = os(0x0001_0100, 82);
        assert_eq!(verify(&b82, &beta, &hex(&sha256(&b82))), Ok(()));
        let b81 = os(0x0001_0100, 81);
        assert!(verify(&b81, &beta, &hex(&sha256(&b81))).is_err());
    }

    /// The real 1.0.0 release, checked and downloaded (network: `cargo test -- --ignored live`).
    #[test]
    #[ignore]
    fn live() {
        use tauri::async_runtime::block_on as block;
        let r = block(check()).unwrap();
        println!("{r:?}");
        let dir = std::env::temp_dir().join(format!("os-release-test-{}", std::process::id()));
        let p = block(download(&dir, false)).unwrap();
        println!("{}", p.display());
        assert!(block(download(&dir, false)).unwrap() == p, "a second download keeps the file");
        let _ = fs::remove_dir_all(&dir);
    }
}
