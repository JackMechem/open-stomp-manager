//! Linux: the udev rules that let a logged-in user reach the pedal over USB (update mode's HID device and Open Stomp's
//! serial port). The .deb / .rpm install them (`linux/70-open-stomp.rules`, tauri.conf.json); for the AppImage and
//! builds from source the Manager can write them itself, through pkexec (the system's own password prompt). NixOS keeps
//! /etc read-only: there the user adds the rules to their configuration instead.

use serde::Serialize;
use std::path::Path;

/// The rules, as the packages install them.
pub const RULES: &str = include_str!("../linux/70-open-stomp.rules");
/// Where the button writes them (the packages use /usr/lib/udev/rules.d, the distribution's place).
pub const RULES_PATH: &str = "/etc/udev/rules.d/70-open-stomp.rules";
const INSTALLED: [&str; 3] =
    [RULES_PATH, "/usr/lib/udev/rules.d/70-open-stomp.rules", "/lib/udev/rules.d/70-open-stomp.rules"];

/// What the Install page and the banner offer.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UsbAccess {
    /// Only Linux needs any of this (macOS and Windows use their built-in drivers).
    pub linux: bool,
    pub nixos: bool,
    /// The Manager's rules file is already in place (permission still refused: replug, or log out and in).
    pub installed: bool,
    /// The button can work: Linux, not NixOS, pkexec present.
    pub can_set_up: bool,
    /// The rule lines (no comments), to show or copy.
    pub rules: String,
    /// NixOS: what to add to configuration.nix.
    pub nix: String,
}

fn rule_lines() -> Vec<&'static str> {
    RULES.lines().filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#')).collect()
}

/// NixOS: as a package's rules file, not `services.udev.extraRules`: those land in 99-local.rules, after
/// 73-seat-late.rules has applied `uaccess`, so the tag would do nothing.
fn nix_snippet() -> String {
    let mut s = String::from("services.udev.packages = [\n  (pkgs.writeTextDir \"lib/udev/rules.d/70-open-stomp.rules\" ''\n");
    for l in rule_lines() {
        s.push_str("    ");
        s.push_str(l);
        s.push('\n');
    }
    s.push_str("  '')\n];");
    s
}

fn find_in_path(name: &str) -> Option<std::path::PathBuf> {
    std::env::var_os("PATH")?.to_str()?.split(':').map(|d| Path::new(d).join(name)).find(|p| p.is_file())
}

pub fn status() -> UsbAccess {
    let linux = cfg!(target_os = "linux");
    let nixos = linux && Path::new("/etc/NIXOS").exists();
    UsbAccess {
        linux,
        nixos,
        installed: linux && INSTALLED.iter().any(|p| Path::new(p).exists()),
        can_set_up: linux && !nixos && find_in_path("pkexec").is_some(),
        rules: rule_lines().join("\n"),
        nix: nix_snippet(),
    }
}

/// Run as root by pkexec: the rules (passed as $1, never pasted into the script) written to RULES_PATH, then udev
/// reloaded and the pedals already plugged in seen again.
const SCRIPT: &str = "umask 022 && printf '%s\\n' \"$1\" > /etc/udev/rules.d/70-open-stomp.rules && \
udevadm control --reload-rules && udevadm trigger --subsystem-match=hidraw --subsystem-match=tty";

/// Write the rules through pkexec. Ok: what to tell the user.
pub fn set_up() -> Result<String, String> {
    let st = status();
    if !st.linux {
        return Err("Only Linux needs USB access set up.".into());
    }
    if st.nixos {
        return Err("On NixOS add the lines shown to your configuration (services.udev.extraRules) and rebuild.".into());
    }
    let pkexec = find_in_path("pkexec").ok_or("pkexec isn't installed: add the rules by hand, as shown.")?;
    let out = std::process::Command::new(pkexec)
        .args(["/bin/sh", "-c", SCRIPT, "sh", RULES])
        .output()
        .map_err(|e| format!("Couldn't run pkexec: {e}"))?;
    match out.status.code() {
        Some(0) => Ok("USB access is set up. Unplug the pedal and plug it in again.".into()),
        // pkexec: 126 the password prompt was dismissed, 127 not authorised
        Some(126) | Some(127) => Err("USB access was not set up: the password wasn't given.".into()),
        _ => {
            let err = String::from_utf8_lossy(&out.stderr);
            Err(format!("Setting up USB access failed: {}", err.trim()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rules_cover_update_mode_and_the_serial_port_for_the_logged_in_user() {
        let lines = rule_lines();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].contains(r#"SUBSYSTEM=="hidraw""#) && lines[0].contains(r#""9527""#) && lines[0].contains(r#""c157""#));
        assert!(lines[1].contains(r#"SUBSYSTEM=="tty""#) && lines[1].contains(r#""3962""#) && lines[1].contains(r#""2000""#) && lines[1].contains("ID_MM_DEVICE_IGNORE"));
        assert!(lines.iter().all(|l| l.contains(r#"TAG+="uaccess""#) && !l.contains("GROUP") && !l.contains("MODE")));
    }

    #[test]
    fn the_nix_snippet_holds_the_same_rules() {
        let n = nix_snippet();
        // (not extraRules: 99-local.rules comes after uaccess is applied)
        assert!(n.starts_with("services.udev.packages = [\n") && n.contains("rules.d/70-open-stomp.rules") && n.ends_with("];"));
        assert!(!n.contains("extraRules"));
        assert!(rule_lines().iter().all(|l| n.contains(l)));
        // (a Nix '' string: no '' or ${ inside the rules)
        assert!(!RULES.contains("''") && !RULES.contains("${"));
    }

    #[test]
    fn the_script_takes_the_rules_as_an_argument() {
        assert!(SCRIPT.contains("\"$1\"") && !SCRIPT.contains("SUBSYSTEM"));
        assert!(SCRIPT.contains(RULES_PATH));
    }
}
