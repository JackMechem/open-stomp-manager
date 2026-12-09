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
mod fw_pack;
mod fw_proto;
mod backup;
mod hub;
mod import;
mod log;
mod logbook;
mod update;
mod view;

use std::path::PathBuf;

use hub::{Call, Cmd, Hub, Snapshot};
use tauri::{Manager, State};

/// The release version (workspace `Cargo.toml`, the single source of truth).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Short git commit of the build, empty when built outside a git checkout.
pub const GIT_HASH: &str = env!("STOMP_GIT_HASH");
/// Version of the open-stomp library the app was built against (from `Cargo.lock`).
pub const LIB_VERSION: &str = env!("STOMP_LIB_VERSION");

/// `0.9.0 (1a2b3c4d)`, or just the version without git info.
pub fn version_long() -> String {
    if GIT_HASH.is_empty() { VERSION.to_owned() } else { format!("{VERSION} ({GIT_HASH})") }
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

/// Custom firmware (private): its state and latest status line; then its jobs (results come as `fw` and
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
            app.manage(fw::Fw::spawn(app.handle().clone()));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            snapshot,
            command,
            log_rows,
            log_export,
            read_preset_file,
            export_presets,
            open_link,
            read_theme,
            write_theme,
            fw_snapshot,
            fw_job,
            fw_cancel
        ])
        .build(tauri::generate_context!())
        .expect("build the Tauri app")
        .run(|app, event| {
            // let go of a pedal on Bluetooth before quitting, or BlueZ may keep a connection to it
            if let tauri::RunEvent::Exit = event
                && let Some(fw) = app.try_state::<fw::Fw>()
            {
                fw.shutdown();
            }
        });
}
