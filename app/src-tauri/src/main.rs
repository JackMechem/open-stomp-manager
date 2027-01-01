//! Open Stomp Manager: an open editor and live monitor for the SORAN Dual Stomp.
//!
//! Rust runs the pedal engine ([`hub`]) and hands the frontend (`app/src`, React) the pedal state
//! as JSON sections ([`view`]); the frontend sends edits back through the `command` command.
//!
//! Usage: `open-stomp-manager [--replay <capture.log>] [--speed <x>] [--version]`

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod fw;
mod fw_ble;
mod fw_convert;
mod fw_data;
mod fw_fx;
mod fw_layout;
mod fw_light;
mod fw_log;
mod fw_presets;
mod fw_pack;
mod fw_proto;
mod fw_shell;
mod fw_release;
mod fx_library;
mod backup;
mod hub;
mod import;
mod install;
mod log;
mod logbook;
#[cfg_attr(target_os = "wasi", path = "passthrough_web.rs")]
mod passthrough;
#[cfg(not(target_os = "wasi"))]
mod passthrough_dsp;
mod t3k;
mod update;
mod usb_access;
mod view;

use std::path::PathBuf;

use hub::{Call, Cmd, Hub, Snapshot};
use tauri::{Emitter, Manager, State};

/// The release version (workspace `Cargo.toml`, the single source of truth).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Short git commit of the build, empty when built outside a git checkout.
pub const GIT_HASH: &str = env!("STOMP_GIT_HASH");
/// Version of the open-stomp library the app was built against (from `Cargo.lock`).
pub const LIB_VERSION: &str = env!("STOMP_LIB_VERSION");

/// `0.9.0 (1a2b3c4d)`, or just the version without git info; `0.9.0-web` in the browser build (web/).
pub fn version_long() -> String {
    let v = if cfg!(target_os = "wasi") { format!("{VERSION}-web") } else { VERSION.to_owned() };
    if GIT_HASH.is_empty() { v } else { format!("{v} ({GIT_HASH})") }
}

/// Milliseconds since 1970 (0 if the clock is before it): when a job started, for the frontend's elapsed time.
pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// The system's folder for temporary files (the browser build has its own, web/).
pub fn temp_root() -> PathBuf {
    if cfg!(target_os = "wasi") { PathBuf::from("/tmp") } else { std::env::temp_dir() }
}

/// A temporary folder of this run's own.
pub fn temp_folder(name: &str) -> PathBuf {
    if cfg!(target_os = "wasi") { temp_root().join(name) } else { temp_root().join(format!("{name}-{}", std::process::id())) }
}

/// Threads worth starting (the browser build is told by the page).
pub fn threads() -> usize {
    std::thread::available_parallelism().map(|t| t.get()).ok().or_else(|| std::env::var("OPEN_STOMP_THREADS").ok()?.parse().ok()).unwrap_or(1)
}

/// Release builds on Windows use the GUI subsystem (no console window), so terminal output from
/// `--help` / `--version` would vanish. Attach to the console of the shell that launched us.
#[cfg(windows)]
fn attach_console() {
    use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
    // SAFETY: no preconditions; fails harmlessly when there is no parent console.
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

/// Everything the frontend needs to start: the latest value of every section.
#[tauri::command]
fn snapshot(hub: State<'_, Hub>) -> Snapshot {
    hub.snapshot()
}

#[tauri::command]
fn command(hub: State<'_, Hub>, cmd: Cmd) {
    hub.command(cmd);
}

/// Rows `start..start + count` of the filtered activity log.
#[tauri::command]
fn log_rows(hub: State<'_, Hub>, start: usize, count: usize) -> Vec<log::RowView> {
    hub.log().rows(start, count)
}

/// The filtered activity log as text.
#[tauri::command]
fn log_export(hub: State<'_, Hub>) -> String {
    hub.log().export()
}

/// What a log file starts with: which Manager, pedal and firmware.
fn log_head(fw: &fw::Fw) -> String {
    let s = fw.snapshot().state;
    format!(
        "Open Stomp Manager {}\nPedal firmware: {}\nConnection: {}\n{}\n\n",
        env!("CARGO_PKG_VERSION"),
        s.version.as_deref().unwrap_or("not connected"),
        s.port.as_deref().unwrap_or("–"),
        chrono::Local::now().format("%Y-%m-%d %H:%M:%S")
    )
}

/// Save the whole activity log, whatever the filter shows, as a text file.
#[tauri::command]
fn log_save(hub: State<'_, Hub>, fw: State<'_, fw::Fw>, path: String) -> Result<(), String> {
    let text = log_head(&fw) + &hub.log().export_all();
    std::fs::write(&path, text).map_err(|e| format!("{path}: {e}"))
}

/// Record every line to and from a pedal on Open Stomp to this file, or stop (no path).
#[tauri::command]
fn log_record(fw: State<'_, fw::Fw>, path: Option<String>) -> Result<(), String> {
    fw_log::record(path.as_deref(), &log_head(&fw))
}

/// The pedal's saved crashes, as the page has them, as a text file.
#[tauri::command]
fn crashes_save(path: String, text: String) -> Result<(), String> {
    std::fs::write(&path, text).map_err(|e| format!("{path}: {e}"))
}

#[tauri::command]
fn log_recording() -> bool {
    fw_log::recording()
}

/// What importing a preset file would do ([`backup::Plan`]).
#[tauri::command]
async fn read_preset_file(hub: State<'_, Hub>, path: String) -> Result<serde_json::Value, String> {
    hub.call(Call::Plan { path })
}

/// Save preset `preset` (0-based), or everything when `None`, to `path`, reading the models it
/// uses from the pedal first.
#[tauri::command]
async fn export_presets(hub: State<'_, Hub>, preset: Option<u8>, path: String) -> Result<serde_json::Value, String> {
    hub.call(Call::Export { preset, path })
}

/// Custom firmware: its state and latest status line; then its jobs (results come as `fw` and
/// `fw-status` events), and stopping a bulk import.
#[tauri::command]
fn fw_snapshot(fw: State<'_, fw::Fw>) -> fw::FwSnapshot {
    fw.snapshot()
}

#[tauri::command]
fn fw_job(fw: State<'_, fw::Fw>, job: fw::Job) {
    fw.send(job);
}

#[tauri::command]
fn fw_cancel(fw: State<'_, fw::Fw>) {
    fw.cancel();
}

/// Screen mirroring (firmware build 64): the screen view opened / closed, the screen itself (raw RGB565, 320 x 240,
/// fetched after each `fw-screen` event), and a screenshot with a note into Pictures/Open Stomp.
/// Settings > Connection: how to reach a pedal on the custom firmware (Auto, USB or Bluetooth).
#[tauri::command]
fn fw_via(fw: State<'_, fw::Fw>) -> fw::Via {
    fw.via()
}

#[tauri::command]
fn fw_set_via(app: tauri::AppHandle, fw: State<'_, fw::Fw>, via: fw::Via) -> Result<(), String> {
    fw.set_via(via);
    via.save(&app)
}

/// Disconnect from the pedal and leave it alone (either firmware), or look for it again.
#[tauri::command]
fn set_released(hub: State<'_, Hub>, fw: State<'_, fw::Fw>, on: bool) {
    hub.command(if on { Cmd::Disconnect } else { Cmd::Reconnect });
    fw.set_released(on);
}

#[tauri::command]
fn fw_screen_watch(fw: State<'_, fw::Fw>, on: bool) {
    fw.screen_watch(on);
}

#[tauri::command]
fn fw_screen(fw: State<'_, fw::Fw>) -> tauri::ipc::Response {
    tauri::ipc::Response::new(fw.screen())
}

/// Where flash backups go: Documents/Open Stomp/Backups (the app's data folder without a Documents folder). The user
/// may put backups made with other tools there.
fn backups_dir(app: &tauri::AppHandle) -> PathBuf {
    match app.path().document_dir() {
        Ok(d) => d.join("Open Stomp").join("Backups"),
        Err(_) => app.path().app_data_dir().map(|d| d.join("backups")).unwrap_or_else(|_| PathBuf::from("backups")),
    }
}

/// Where pedal data backups go (fw_data.rs): Documents/Open Stomp/Data (the app's data folder without Documents).
fn data_dir(app: &tauri::AppHandle) -> PathBuf {
    match app.path().document_dir() {
        Ok(d) => d.join("Open Stomp").join("Data"),
        Err(_) => app.path().app_data_dir().map(|d| d.join("data")).unwrap_or_else(|_| PathBuf::from("data")),
    }
}

/// Where preset exports go by default: Documents/Open Stomp/Presets (made if missing).
/// Make `dir` (and its parents) if it isn't there.
fn make_folder(dir: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))
}

/// Make `dir` if needed and open it in the file manager.
fn open_folder(dir: &std::path::Path) -> Result<(), String> {
    make_folder(dir)?;
    tauri_plugin_opener::open_path(dir, None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
fn fw_presets_dir(app: tauri::AppHandle) -> Result<String, String> {
    let dir = match app.path().document_dir() {
        Ok(d) => d.join("Open Stomp").join("Presets"),
        Err(_) => app.path().app_data_dir().map(|d| d.join("presets")).map_err(|e| e.to_string())?,
    };
    make_folder(&dir)?;
    Ok(dir.display().to_string())
}

/// What importing a preset export (.ospreset / .ospresets) would do on the pedal connected now.
#[tauri::command]
async fn fw_preset_plan(app: tauri::AppHandle, path: String, mode: fw_presets::ImportMode) -> Result<fw_presets::ImportPlan, String> {
    tauri::async_runtime::spawn_blocking(move || app.state::<fw::Fw>().preset_plan(path, mode)).await.map_err(|e| e.to_string())?
}

/// Where update files are looked for: the Firmware folder next to the backups, and Downloads (where a release lands).
fn firmware_dirs(app: &tauri::AppHandle) -> Vec<(String, PathBuf)> {
    let mut v = Vec::new();
    if let Ok(d) = app.path().document_dir() {
        v.push(("Firmware folder".to_string(), d.join("Open Stomp").join("Firmware")));
    }
    if let Ok(d) = app.path().download_dir() {
        v.push(("Downloads".to_string(), d));
    }
    v
}

/// Where screenshots go: Pictures/Open Stomp (home/Open Stomp without a Pictures folder).
fn shots_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().picture_dir().or_else(|_| app.path().home_dir()).map_err(|e| e.to_string())?.join("Open Stomp"))
}

#[tauri::command]
fn fw_screen_save(app: tauri::AppHandle, fw: State<'_, fw::Fw>, note: String) -> Result<String, String> {
    let dir = shots_dir(&app)?;
    make_folder(&dir)?;
    let stem = chrono::Local::now().format("Open Stomp %Y-%m-%d %H-%M-%S").to_string();
    let png = dir.join(format!("{stem}.png"));
    std::fs::write(&png, fw::screen_png(&fw.screen())).map_err(|e| format!("{}: {e}", png.display()))?;
    // a note, if one was written, goes beside the picture, with the firmware it shows
    if !note.trim().is_empty() {
        let version = fw.snapshot().state.version.unwrap_or_default();
        let version = version.split(" model=").next().unwrap_or_default();
        let text = format!("{}\n\nfirmware: {version}\n", note.trim());
        std::fs::write(dir.join(format!("{stem}.txt")), text).map_err(|e| e.to_string())?;
    }
    Ok(png.display().to_string())
}

/// Open the screenshots' folder (Pictures/Open Stomp) in the file manager.
#[tauri::command]
fn fw_screenshots_open_folder(app: tauri::AppHandle) -> Result<(), String> {
    let dir = shots_dir(&app)?;
    open_folder(&dir)
}

/// A saved screenshot: its file name (`Open Stomp 2026-12-10 12-05-01.png`), its note (the .txt beside it) and when it was taken.
#[derive(serde::Serialize)]
struct Shot {
    name: String,
    note: String,
    /// Seconds since 1970 (the file's modification time).
    time: u64,
}

/// The screenshots in Pictures/Open Stomp, newest first.
#[tauri::command]
fn fw_screenshots(app: tauri::AppHandle) -> Result<Vec<Shot>, String> {
    let dir = shots_dir(&app)?;
    let Ok(rd) = std::fs::read_dir(&dir) else { return Ok(Vec::new()) };
    let mut out: Vec<Shot> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let stem = name.strip_suffix(".png")?.to_string();
            let time = e.metadata().ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
            let note = std::fs::read_to_string(dir.join(format!("{stem}.txt"))).unwrap_or_default();
            Some(Shot { name, note: note.trim().to_string(), time })
        })
        .collect();
    out.sort_by(|a, b| b.time.cmp(&a.time).then_with(|| b.name.cmp(&a.name)));
    Ok(out)
}

/// A screenshot file's name as fw_screenshots lists it: no folders, a .png.
fn shot_path(app: &tauri::AppHandle, name: &str) -> Result<PathBuf, String> {
    if !name.ends_with(".png") || name.contains(['/', '\\']) || name.starts_with('.') {
        return Err(format!("not a screenshot: {name}"));
    }
    Ok(shots_dir(app)?.join(name))
}

#[tauri::command]
fn fw_screenshot(app: tauri::AppHandle, name: String) -> Result<tauri::ipc::Response, String> {
    let path = shot_path(&app, &name)?;
    std::fs::read(&path).map(tauri::ipc::Response::new).map_err(|e| format!("{}: {e}", path.display()))
}

/// Delete a screenshot and its note.
#[tauri::command]
fn fw_screenshot_delete(app: tauri::AppHandle, name: String) -> Result<(), String> {
    let path = shot_path(&app, &name)?;
    std::fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let _ = std::fs::remove_file(path.with_extension("txt"));
    Ok(())
}

/// Install firmware ([`install`]): what the Install page shows on opening, the backups, a backup read through the hub's
/// MIDI link (progress as `install-backup` events), checking a file against a backup, watching for the pedal in update
/// mode (`install-device`), and flashing (`install-flash`).
#[tauri::command]
fn install_state(install: State<'_, install::Install>) -> install::InstallSnapshot {
    install.snapshot()
}

#[tauri::command]
fn install_backups(install: State<'_, install::Install>) -> Vec<install::BackupInfo> {
    install.store().list()
}

#[tauri::command]
fn install_backup_start(hub: State<'_, Hub>, install: State<'_, install::Install>) -> Result<(), String> {
    let (link, pedal) = hub.lease()?;
    install.start_backup(link, pedal)
}

/// Linux USB access: whether the udev rules are there and what can be done (usb_access.rs).
#[tauri::command]
fn usb_access_status() -> usb_access::UsbAccess {
    usb_access::status()
}

/// Write the udev rules through pkexec (it asks for the password itself; runs off the UI thread).
#[tauri::command]
async fn usb_access_set_up() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(usb_access::set_up).await.map_err(|e| e.to_string())?
}

/// Open the backups folder (made if it isn't there yet), where backups made with other tools can be put.
#[tauri::command]
fn install_open_folder(install: State<'_, install::Install>) -> Result<(), String> {
    open_folder(&install.store().dir)
}

/// The update files in the Firmware folder and Downloads, newest first.
#[tauri::command]
async fn install_find_firmware(app: tauri::AppHandle) -> Result<Vec<install::FoundFile>, String> {
    let dirs = firmware_dirs(&app);
    tauri::async_runtime::spawn_blocking(move || install::find_firmware(&dirs)).await.map_err(|e| e.to_string())
}

/// Open the Firmware folder (made if it isn't there yet).
#[tauri::command]
fn install_open_firmware_folder(app: tauri::AppHandle) -> Result<(), String> {
    let dir = firmware_dirs(&app).into_iter().next().map(|(_, d)| d).ok_or("no Documents folder")?;
    open_folder(&dir)
}

/// The newest Open Stomp firmware releases on GitHub (fw_release.rs): stable and, when newer, beta.
#[tauri::command]
async fn fw_release_check() -> Result<fw_release::Releases, String> {
    fw_release::check().await
}

/// Download a release `fw_release_check` found (`beta`: the beta) into the Firmware folder (never installs it); its
/// path.
#[tauri::command]
async fn fw_release_download(app: tauri::AppHandle, beta: bool) -> Result<String, String> {
    let dir = firmware_dirs(&app).into_iter().next().map(|(_, d)| d).ok_or("no Documents folder")?;
    fw_release::download(&dir, beta).await.map(|p| p.to_string_lossy().into_owned())
}

/// The update channel (update.rs): "stable" or "beta".
#[tauri::command]
fn update_channel(app: tauri::AppHandle) -> update::Channel {
    update::channel(&app)
}

/// Choose the update channel, then look for updates on it.
#[tauri::command]
fn set_update_channel(app: tauri::AppHandle, hub: State<'_, Hub>, channel: update::Channel) -> Result<(), String> {
    update::set_channel(&app, channel)?;
    hub.command(Cmd::CheckUpdates);
    Ok(())
}

/// Open a firmware release page in the browser (only this repository's releases).
#[tauri::command]
fn fw_release_page(url: String) -> Result<(), String> {
    if !url.starts_with(fw_release::RELEASES) {
        return Err("not a firmware release page".into());
    }
    tauri_plugin_opener::open_url(url, None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
fn install_backup_cancel(install: State<'_, install::Install>) {
    install.cancel_backup();
}

#[tauri::command]
fn install_backup_reveal(install: State<'_, install::Install>, id: String) -> Result<(), String> {
    let path = install.store().path(&id)?;
    tauri_plugin_opener::reveal_item_in_dir(path).map_err(|e| e.to_string())
}

/// "Save a copy…": `path` from the save dialog.
#[tauri::command]
async fn install_backup_export(app: tauri::AppHandle, id: String, path: String) -> Result<(), String> {
    blocking(app, move |i, _| i.store().export(&id, std::path::Path::new(&path))).await
}

/// Run `f` on a blocking thread (the check replays 16 MB; a flash waits for the device), off the async runtime.
async fn blocking<T: Send + 'static>(
    app: tauri::AppHandle,
    f: impl FnOnce(&install::Install, &tauri::AppHandle) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || f(&app.state::<install::Install>(), &app)).await.map_err(|e| e.to_string())?
}

/// Pedal data backups (Open Stomp build 66 on: `flashread`; restore build 67: `datawrite`). Making and restoring
/// one are fw jobs (`dataBackup`, `dataRestore`); these list, check and show them.
#[tauri::command]
async fn fw_data_list(app: tauri::AppHandle) -> Result<Vec<fw_data::DataInfo>, String> {
    tauri::async_runtime::spawn_blocking(move || Ok(app.state::<fw::Fw>().data_store()?.list())).await.map_err(|e| e.to_string())?
}

/// The unit CRCs of the pedal connected with Open Stomp (build 66 on), or Err.
fn data_unit(fw: &fw::Fw) -> Result<Vec<(String, u32)>, String> {
    fw.flash_crcs(install::ID_REGIONS.iter().map(|(n, a, l)| (n.to_string(), *a, *l)).collect())
}

/// The ids of the data backups read from the pedal connected now.
#[tauri::command]
async fn fw_data_this_pedal(app: tauri::AppHandle) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let fw = app.state::<fw::Fw>();
        let unit = data_unit(&fw)?;
        Ok(fw.data_store()?.list().into_iter().filter(|d| d.meta.as_ref().is_some_and(|m| m.same_unit(&unit))).map(|d| d.id).collect())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// TONE3000: pick a tone in the browser (the Select flow), and read it and its models.
#[tauri::command]
async fn t3k_pick(kind: fw::Kind) -> Result<t3k::Picked, String> {
    t3k::pick(kind).await
}

/// TONE3000: stop waiting for the browser.
#[tauri::command]
fn t3k_cancel() {
    t3k::cancel()
}

/// TONE3000: download the models picked into a folder for the pack import; returns the folder.
#[tauri::command]
async fn t3k_download(kind: fw::Kind, title: String, models: Vec<t3k::Model>) -> Result<String, String> {
    t3k::download(kind, &title, &models).await
}

/// The name a NAM model or IR file is imported under unless the user gives another (and whether it converts at all).
#[tauri::command]
async fn fw_import_name(kind: fw::Kind, path: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || fw::import_name(kind, &path)).await.map_err(|e| e.to_string())?
}

/// What an effect module file (.osfx) is, read here before it is sent (build 77 on).
#[tauri::command]
async fn fw_fx_inspect(path: String) -> Result<fw_fx::FileInfo, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = std::fs::read(&path).map_err(|e| format!("{path}: {e}"))?;
        fw_fx::inspect(&bytes)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// What a UI shell file (.osshell) is and whether the connected pedal takes it, read here before it is sent.
#[tauri::command]
async fn fw_shell_inspect(app: tauri::AppHandle, path: String) -> Result<fw_shell::FileInfo, String> {
    let pedal = app.state::<fw::Fw>().shell_target();
    tauri::async_runtime::spawn_blocking(move || fw_shell::inspect(&fw_shell::read(&path)?, pedal)).await.map_err(|e| e.to_string())?
}

/// The shells this Manager comes with, and whether the connected pedal takes them.
#[tauri::command]
fn fw_shells_included(app: tauri::AppHandle) -> Vec<fw_shell::FileInfo> {
    fw_shell::included(app.state::<fw::Fw>().shell_target())
}

/// Effect Builder: a module it made, written where the install job reads it; the file's path.
#[tauri::command]
fn builder_module(app: tauri::AppHandle, name: String, bytes: Vec<u8>) -> Result<String, String> {
    if !name.ends_with(".osfx") || name.contains(['/', '\\']) {
        return Err(format!("not a module's file name: {name}"));
    }
    let dir = app.path().app_cache_dir().map_err(|e| e.to_string())?.join("effects");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let path = dir.join(name);
    std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path.to_string_lossy().into())
}

/// Effect Builder: save a module or a drawing where the user chose.
#[tauri::command]
fn builder_save(path: String, bytes: Vec<u8>) -> Result<(), String> {
    std::fs::write(&path, bytes).map_err(|e| format!("Couldn't write {path}: {e}"))
}

/// Effect Builder: read a drawing the user picked.
#[tauri::command]
fn builder_read(path: String) -> Result<String, String> {
    match std::fs::metadata(&path).map(|m| m.len()) {
        Ok(n) if n > 1 << 20 => return Err("this isn't an Effect Builder file".into()),
        _ => {}
    }
    std::fs::read_to_string(&path).map_err(|e| e.to_string())
}

/// The bundled copy of the effects library (app resources `effects/`, made at build time).
fn effects_bundle(app: &tauri::AppHandle) -> PathBuf {
    app.path().resource_dir().map(|d| d.join("effects")).unwrap_or_else(|_| PathBuf::from("effects"))
}

/// The effects library (fx_library.rs) on the update channel, or on `channel` ("stable" / "beta": the Modules page's
/// own choice, #79), each effect with what installing it would do on the pedal connected now. Read again over the
/// network only with `refresh` (or a new channel); offline, the bundled copy.
#[tauri::command]
async fn fx_library(app: tauri::AppHandle, refresh: bool, channel: Option<String>) -> Result<fx_library::LibraryView, String> {
    let (modules, store) = app.state::<fw::Fw>().modules();
    let channel = match channel.as_deref() {
        Some("beta") => update::Channel::Beta,
        Some("stable") => update::Channel::Stable,
        _ => update::channel(&app),
    };
    Ok(fx_library::library(channel, refresh, &effects_bundle(&app), modules.as_deref().unwrap_or(&[]), store.as_ref()).await)
}

/// Download a library effect, check it against the index's SHA-256 and save it for the install job; the file's path
/// and what it is (as `fw_fx_inspect`).
#[tauri::command]
async fn fx_library_fetch(app: tauri::AppHandle, id: String) -> Result<fx_library::Fetched, String> {
    let dir = app.path().app_cache_dir().map_err(|e| e.to_string())?.join("effects");
    fx_library::fetch(&id, &effects_bundle(&app), &dir).await
}

/// Check a data backup (the whole file) before it is put back, against the pedal connected now. `build`: as if the pedal ran that
/// build (before installing it), whether or not one is connected.
#[tauri::command]
async fn fw_data_check(app: tauri::AppHandle, path: String, build: Option<u32>) -> Result<fw_data::DataCheck, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let fw = app.state::<fw::Fw>();
        let st = fw.snapshot().state;
        let (version, blocked) = match build {
            Some(b) => (Some(format!("build {b}")), None),
            None => (st.version.clone(), fw_data::restore_blocked(st.connected, st.transport == Some(fw::Transport::Usb), st.version.as_deref())),
        };
        let unit = if st.connected { data_unit(&fw).ok() } else { None };
        fw_data::check(std::path::Path::new(&path), unit.as_deref(), version.as_deref(), blocked)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn fw_data_open_folder(fw: State<'_, fw::Fw>) -> Result<(), String> {
    let dir = fw.data_store()?.dir;
    open_folder(&dir)
}

#[tauri::command]
fn fw_data_reveal(fw: State<'_, fw::Fw>, id: String) -> Result<(), String> {
    let path = fw.data_store()?.path(&id)?;
    tauri_plugin_opener::reveal_item_in_dir(path).map_err(|e| e.to_string())
}

/// Which backups belong to the pedal connected with the custom firmware (build 66 on: `flashcrc` of its boot program
/// and unit config). Err when it can't tell (no pedal, older firmware).
#[tauri::command]
async fn install_match(app: tauri::AppHandle) -> Result<Vec<String>, String> {
    blocking(app, |i, app| {
        let crcs = app.state::<fw::Fw>().flash_crcs(install::ID_REGIONS.iter().map(|(n, a, l)| (n.to_string(), *a, *l)).collect())?;
        Ok(install::matching(&i.store().list(), &crcs))
    })
    .await
}

#[tauri::command]
async fn install_check(app: tauri::AppHandle, source: install::Source, backup: install::BackupChoice) -> Result<install::CheckSummary, String> {
    blocking(app, move |i, _| install::check(i.store(), &source, &backup)).await
}

#[tauri::command]
fn install_watch(install: State<'_, install::Install>, on: bool) {
    install.watch(on);
}

/// Flash `source` checked against `backup` (a backup's id, or no backup and the model); `token` is the check's
/// (CheckSummary.token). Returns once the first record is about to go, or with why nothing was sent.
#[tauri::command]
async fn install_flash(app: tauri::AppHandle, source: install::Source, backup: install::BackupChoice, token: String) -> Result<(), String> {
    blocking(app, move |i, _| i.flash(source, backup, token)).await
}

#[tauri::command]
fn install_dismiss(install: State<'_, install::Install>) {
    install.dismiss();
}

/// Passthrough (Settings > Audio, passthrough.rs): the audio devices, then playing an input on an output; the state
/// also comes as `passthrough` events.
#[tauri::command]
async fn audio_devices() -> Result<passthrough::Devices, String> {
    tauri::async_runtime::spawn_blocking(passthrough::devices).await.map_err(|e| e.to_string())?
}

#[tauri::command]
fn passthrough_state(engine: State<'_, passthrough::Engine>) -> passthrough::PassState {
    engine.state()
}

/// Play `input` on `output` (device ids from `audio_devices`) at `volume` (0–100).
#[tauri::command]
async fn passthrough_start(app: tauri::AppHandle, input: String, output: String, volume: f64) -> Result<passthrough::PassState, String> {
    tauri::async_runtime::spawn_blocking(move || app.state::<passthrough::Engine>().start(input, output, volume)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn passthrough_stop(app: tauri::AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || app.state::<passthrough::Engine>().stop()).await.map_err(|e| e.to_string())
}

#[tauri::command]
fn passthrough_volume(engine: State<'_, passthrough::Engine>, volume: f64) {
    engine.set_volume(volume);
}

/// Open a page of the user guide or the project on GitHub in the browser. Other addresses are refused,
/// so the frontend can't be used to open arbitrary links.
#[tauri::command]
fn open_link(url: String) -> Result<(), String> {
    const ALLOWED: [&str; 2] = ["https://open-stomp.dev/", "https://github.com/JackMechem/"];
    if !ALLOWED.iter().any(|a| url.starts_with(a)) {
        return Err(format!("Not a link the app opens: {url}"));
    }
    tauri_plugin_opener::open_url(&url, None::<&str>).map_err(|e| e.to_string())
}

fn is_css(path: &str) -> Result<(), String> {
    let css = std::path::Path::new(path).extension().is_some_and(|e| e.eq_ignore_ascii_case("css"));
    if css { Ok(()) } else { Err("Only .css files can be used as a theme.".into()) }
}

/// The text of a custom theme (a `.css` file the user chose in Settings).
#[tauri::command]
fn read_theme(path: String) -> Result<String, String> {
    is_css(&path)?;
    std::fs::read_to_string(&path).map_err(|e| format!("Couldn't read {path}: {e}"))
}

/// Save a starter theme, to be edited and then loaded as the custom theme.
#[tauri::command]
fn write_theme(path: String, text: String) -> Result<(), String> {
    is_css(&path)?;
    std::fs::write(&path, text).map_err(|e| format!("Couldn't write {path}: {e}"))
}

fn main() {
    #[cfg(windows)]
    if std::env::args().len() > 1 {
        attach_console();
    }
    let mut opts = hub::Options { replay: None, speed: 4.0, library: None };
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--replay" => opts.replay = args.next().map(PathBuf::from),
            "--speed" => opts.speed = args.next().and_then(|s| s.parse().ok()).unwrap_or(opts.speed),
            "-h" | "--help" => {
                println!("Open Stomp Manager {} · open-stomp {LIB_VERSION}", version_long());
                println!("usage: open-stomp-manager [--replay <capture.log>] [--speed <x>] [--version]");
                return;
            }
            "-V" | "--version" => {
                println!("open-stomp-manager {}", version_long());
                println!("open-stomp {LIB_VERSION}");
                return;
            }
            other => eprintln!("ignoring unknown argument {other:?}"),
        }
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(move |app| {
            // `STOMP_DEV=devtools` opens the web inspector (debug builds; or right-click → Inspect)
            #[cfg(debug_assertions)]
            if std::env::var("STOMP_DEV").is_ok_and(|f| f.split(',').any(|f| f.trim() == "devtools"))
                && let Some(w) = app.get_webview_window("main")
            {
                w.open_devtools();
            }
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.set_title(&format!("Open Stomp Manager {VERSION}"));
            }
            // the app's copy of each user slot's model, for backups
            opts.library = app.path().app_data_dir().ok().map(|d| d.join("user-slots"));
            let hub = Hub::spawn(app.handle().clone(), opts);
            app.manage(hub);
            let fw = fw::Fw::spawn(app.handle().clone());
            fw.set_data_dir(data_dir(app.handle()));
            if let Ok(dir) = app.path().app_cache_dir() {
                fw.set_cache_dir(dir.join("pedal"));
            }
            app.manage(fw);
            app.manage(install::Install::new(app.handle().clone(), backups_dir(app.handle())));
            let handle = app.handle().clone();
            app.manage(passthrough::Engine::new(move |s| {
                let _ = handle.emit("passthrough", s);
            }));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            snapshot,
            command,
            log_rows,
            log_export,
            log_save,
            log_record,
            log_recording,
            crashes_save,
            read_preset_file,
            export_presets,
            open_link,
            read_theme,
            write_theme,
            fw_snapshot,
            fw_job,
            builder_module,
            builder_save,
            builder_read,
            fw_cancel,
            fw_screen_watch,
            fw_screen,
            fw_screen_save,
            fw_screenshots,
            fw_screenshot,
            fw_screenshot_delete,
            install_state,
            install_backups,
            install_backup_start,
            install_backup_cancel,
            install_open_folder,
            usb_access_status,
            usb_access_set_up,
            install_find_firmware,
            fw_release_check,
            fw_release_download,
            update_channel,
            set_update_channel,
            fw_via,
            fw_set_via,
            set_released,
            fw_release_page,
            install_open_firmware_folder,
            install_backup_reveal,
            install_backup_export,
            install_match,
            fw_data_list,
            fw_presets_dir,
            fw_preset_plan,
            fw_data_this_pedal,
            fw_data_check,
            fw_fx_inspect,
            fw_shell_inspect,
            fw_shells_included,
            fw_import_name,
            t3k_pick,
            t3k_cancel,
            t3k_download,
            fx_library,
            fx_library_fetch,
            fw_data_open_folder,
            fw_screenshots_open_folder,
            fw_data_reveal,
            install_check,
            install_watch,
            install_flash,
            install_dismiss,
            audio_devices,
            passthrough_state,
            passthrough_start,
            passthrough_stop,
            passthrough_volume
        ])
        .build(tauri::generate_context!())
        .expect("build the Tauri app")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                // let go of a pedal on Bluetooth before quitting, or BlueZ may keep a connection to it
                if let Some(fw) = app.try_state::<fw::Fw>() {
                    fw.shutdown();
                }
                // close the audio streams rather than leave them to the exit
                if let Some(p) = app.try_state::<passthrough::Engine>() {
                    p.stop();
                }
            }
        });
}
