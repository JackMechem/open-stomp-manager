//! The desktop app's build metadata (../../app/src-tauri/build.rs), for the browser build.
use std::process::Command;

fn main() {
    let hash = Command::new("git").args(["rev-parse", "--short=8", "HEAD"]).output().ok().filter(|o| o.status.success());
    println!("cargo:rustc-env=STOMP_GIT_HASH={}", hash.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned()).unwrap_or_default());
    let after = |file: &str, start: &str| {
        println!("cargo:rerun-if-changed={file}");
        let t = std::fs::read_to_string(file).unwrap_or_default();
        let mut l = t.lines().skip_while(|l| *l != start).skip(1);
        l.find_map(|l| l.strip_prefix("version = \"")?.strip_suffix('"').map(str::to_owned)).expect(start)
    };
    println!("cargo:rustc-env=CARGO_PKG_VERSION={}", after("../../Cargo.toml", "[workspace.package]"));
    println!("cargo:rustc-env=STOMP_LIB_VERSION={}", after("../Cargo.lock", "name = \"open-stomp\""));
}
