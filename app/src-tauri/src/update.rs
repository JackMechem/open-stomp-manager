//! Updates: at startup, and when asked, look at the newest release's `latest.json` (published by
//! the release workflow for every release, betas included).
//!
//! The update channel (Settings > About, kept in the app's config folder): Stable reads
//! `releases/latest/download/latest.json` (GitHub's `releases/latest` skips pre-releases); Beta looks
//! up the newest published release of either kind and reads that release's `latest.json`, so a beta
//! tester moves on to the next stable release once it is newer than their beta.
//!
//! Release builds on macOS and installed Windows copies download the update, install it once no
//! import, restore or export is running (the hub decides when) and restart. Everywhere else (Linux,
//! the portable Windows zip, Nix and debug builds) the app only says a newer version is out and
//! links to its release page.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use tauri_plugin_updater::{Update, UpdaterBuilder, UpdaterExt};

pub const RELEASES: &str = "https://github.com/JackMechem/open-stomp-manager/releases";
const RELEASE_LIST: &str = "https://api.github.com/repos/JackMechem/open-stomp-manager/releases?per_page=30";

/// Which releases the updater follows.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    /// Full releases only.
    #[default]
    Stable,
    /// Pre-releases (vX.Y.Z-beta.N) too.
    Beta,
}

fn channel_file(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|d| d.join("update-channel"))
}

/// The channel chosen in Settings (Stable when none was, or the file can't be read).
pub fn channel(app: &AppHandle) -> Channel {
    let text = channel_file(app).and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
    match text.trim() {
        "beta" => Channel::Beta,
        _ => Channel::Stable,
    }
}

pub fn set_channel(app: &AppHandle, c: Channel) -> Result<(), String> {
    let f = channel_file(app).ok_or("no config folder")?;
    if let Some(d) = f.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    std::fs::write(&f, if c == Channel::Beta { "beta\n" } else { "stable\n" }).map_err(|e| e.to_string())
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

/// The `latest.json` of the newest published release of either kind (a list as GitHub's API gives it).
fn newest_manifest(list: &[GhRelease]) -> Option<String> {
    list.iter()
        .filter(|r| !r.draft)
        .filter_map(|r| {
            let v = semver::Version::parse(r.tag_name.trim_start_matches('v')).ok()?;
            let a = r.assets.iter().find(|a| a.name == "latest.json")?;
            Some((v, a.browser_download_url.clone()))
        })
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, url)| url)
}

/// Beta: the newest release's `latest.json`. None (offline, GitHub busy): the stable one is read.
async fn beta_endpoint() -> Option<String> {
    let c = crate::fw_release::client().ok()?;
    let r = c.get(RELEASE_LIST).header("Accept", "application/vnd.github+json").send().await.ok()?;
    if !r.status().is_success() {
        return None;
    }
    let list: Vec<GhRelease> = serde_json::from_slice(&r.bytes().await.ok()?).ok()?;
    newest_manifest(&list)
}

/// The `update` section.
#[derive(Serialize, Clone, Debug, PartialEq, Default)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum UpdateView {
    #[default]
    Idle,
    /// `manual`: the user asked, so the answer is shown even when there's nothing new.
    Checking { manual: bool },
    UpToDate { manual: bool },
    /// A newer release this copy can't install by itself.
    Available { version: String, url: String },
    Downloading { version: String, percent: Option<u8> },
    /// Downloaded; it installs once the pedal work in progress is done.
    Ready { version: String },
    Installing { version: String },
    Failed { message: String, url: String },
}

impl UpdateView {
    /// A check or an install is under way.
    pub fn busy(&self) -> bool {
        matches!(
            self,
            UpdateView::Checking { .. }
                | UpdateView::Downloading { .. }
                | UpdateView::Ready { .. }
                | UpdateView::Installing { .. }
        )
    }

    /// The release page to open, when there is one to show.
    pub fn url(&self) -> Option<&str> {
        match self {
            UpdateView::Available { url, .. } | UpdateView::Failed { url, .. } => Some(url),
            _ => None,
        }
    }
}

/// What a check reports back to the hub.
pub enum Event {
    View(UpdateView),
    /// Downloaded and verified, waiting to be installed.
    Ready(Box<Update>, Vec<u8>),
}

pub fn release_url(version: &str) -> String {
    format!("{RELEASES}/tag/v{version}")
}

/// Whether this copy can replace itself.
pub fn can_install() -> bool {
    if cfg!(debug_assertions) || cfg!(target_os = "linux") {
        return false;
    }
    let Ok(exe) = std::env::current_exe() else { return false };
    if exe.starts_with("/nix/store") {
        return false;
    }
    // the installer puts an uninstaller next to the app; the portable zip has none
    !cfg!(windows) || exe.with_file_name("uninstall.exe").exists()
}

/// Check in the background. A failed check at startup (offline, say) says nothing.
pub fn check(app: AppHandle, manual: bool, send: impl Fn(Event) + Send + Sync + 'static) {
    send(Event::View(UpdateView::Checking { manual }));
    tauri::async_runtime::spawn(async move {
        match run(&app, manual, &send).await {
            Ok(Some(view)) => send(Event::View(view)),
            Ok(None) => {}
            Err(e) if manual => send(Event::View(UpdateView::Failed {
                message: format!("Couldn't check for updates: {e}"),
                url: RELEASES.into(),
            })),
            Err(_) => send(Event::View(UpdateView::Idle)),
        }
    });
}

async fn run(
    app: &AppHandle,
    manual: bool,
    send: &(impl Fn(Event) + Send + Sync),
) -> tauri_plugin_updater::Result<Option<UpdateView>> {
    if !can_install() {
        // `latest.json` has no bundle for these copies, so note the newer version and decline it:
        // the check then ends without looking for one
        let newer = Arc::new(Mutex::new(None));
        let seen = newer.clone();
        builder(app).await?
            .version_comparator(move |current, release| {
                if release.version > current {
                    *seen.lock().expect("update lock") = Some(release.version.to_string());
                }
                false
            })
            .build()?
            .check()
            .await?;
        let newer = newer.lock().expect("update lock").take();
        return Ok(Some(match newer {
            Some(version) => UpdateView::Available { url: release_url(&version), version },
            None => UpdateView::UpToDate { manual },
        }));
    }
    let Some(update) = builder(app).await?.build()?.check().await? else {
        return Ok(Some(UpdateView::UpToDate { manual }));
    };
    let version = update.version.clone();
    send(Event::View(UpdateView::Downloading { version: version.clone(), percent: None }));
    let (mut done, mut shown) = (0u64, None);
    // shown even after a startup check: this one would fail again next time
    let bytes = match update
        .download(
            |chunk, total| {
                done += chunk as u64;
                let percent = total.filter(|&t| t > 0).map(|t| (done * 100 / t).min(100) as u8);
                if percent != shown {
                    shown = percent;
                    send(Event::View(UpdateView::Downloading { version: version.clone(), percent }));
                }
            },
            || {},
        )
        .await
    {
        Ok(bytes) => bytes,
        Err(e) => {
            return Ok(Some(UpdateView::Failed {
                message: format!("Couldn't download {version}: {e}"),
                url: release_url(&version),
            }));
        }
    };
    send(Event::Ready(Box::new(update), bytes));
    Ok(None)
}

/// `STOMP_UPDATE_URL=<latest.json URL>` (debug builds, http allowed) checks another manifest.
async fn builder(app: &AppHandle) -> tauri_plugin_updater::Result<UpdaterBuilder> {
    let builder = app.updater_builder();
    match std::env::var("STOMP_UPDATE_URL") {
        Ok(url) if cfg!(debug_assertions) => return builder.endpoints(vec![url.parse()?]),
        _ => {}
    }
    if channel(app) == Channel::Beta
        && let Some(url) = beta_endpoint().await
    {
        return builder.endpoints(vec![url.parse()?]);
    }
    Ok(builder)
}

/// Install a downloaded update and restart into it. On Windows the installer closes the app and
/// starts the new one itself. Returns only when the install failed.
pub fn install(app: &AppHandle, update: &Update, bytes: &[u8]) -> UpdateView {
    match update.install(bytes) {
        Ok(()) => app.restart(),
        Err(e) => UpdateView::Failed {
            message: format!("Couldn't install {}: {e}", update.version),
            url: release_url(&update.version),
        },
    }
}

/// Open a release page in the browser.
pub fn open(url: &str) {
    let _ = tauri_plugin_opener::open_url(url, None::<&str>);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rel(tag: &str, draft: bool, manifest: bool) -> GhRelease {
        let mut assets = vec![GhAsset { name: "x.dmg".into(), browser_download_url: format!("https://example.invalid/{tag}/x.dmg") }];
        if manifest {
            assets.push(GhAsset { name: "latest.json".into(), browser_download_url: format!("https://example.invalid/{tag}/latest.json") });
        }
        GhRelease { tag_name: tag.into(), draft, assets }
    }

    #[test]
    fn beta_follows_the_newest_release_of_either_kind() {
        let url = |t: &str| Some(format!("https://example.invalid/{t}/latest.json"));
        // a beta newer than the stable release
        let list = [rel("v0.12.0", false, true), rel("v0.13.0-beta.1", false, true), rel("v0.11.0", false, true)];
        assert_eq!(newest_manifest(&list), url("v0.13.0-beta.1"));
        // the release after a beta is newer than it: back on stable
        let list = [rel("v0.13.0-beta.2", false, true), rel("v0.13.0", false, true)];
        assert_eq!(newest_manifest(&list), url("v0.13.0"));
        // drafts, releases without a manifest and tags that aren't versions are skipped
        let list = [rel("v0.14.0", true, true), rel("v0.13.1", false, false), rel("nightly", false, true), rel("v0.13.0", false, true)];
        assert_eq!(newest_manifest(&list), url("v0.13.0"));
        assert_eq!(newest_manifest(&[]), None);
    }
}
