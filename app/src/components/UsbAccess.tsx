// Linux: no permission for the pedal's USB devices. Offers to add the Manager's udev rules (usb_access.rs): a button
// that asks for the password through pkexec, or on NixOS the lines for the configuration.

import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import "./UsbAccess.css";

interface Access {
  linux: boolean;
  nixos: boolean;
  installed: boolean;
  canSetUp: boolean;
  rules: string;
  nix: string;
}

/** `what`: the device that was refused, for the heading. */
export default function UsbAccess({ what }: { what: string }) {
  const [access, setAccess] = useState<Access | null>(null);
  const [working, setWorking] = useState(false);
  const [result, setResult] = useState<{ ok: boolean; text: string } | null>(null);
  const [copied, setCopied] = useState(false);
  useEffect(() => {
    invoke<Access>("usb_access_status")
      .then(setAccess)
      .catch(() => setAccess(null));
  }, [result]);
  if (!access?.linux) return null;
  const setUp = async () => {
    setWorking(true);
    setResult(null);
    try {
      setResult({ ok: true, text: await invoke<string>("usb_access_set_up") });
    } catch (e) {
      setResult({ ok: false, text: String(e) });
    } finally {
      setWorking(false);
    }
  };
  const shown = access.nixos ? access.nix : access.rules;
  const copy = () => {
    void navigator.clipboard.writeText(shown).then(() => setCopied(true));
  };
  return (
    <div className="usb-access">
      <strong>This computer doesn't let the Manager use {what}</strong>
      {access.installed && !result?.ok ? (
        <p>
          The Manager's USB rules are installed. Unplug the pedal and plug it in again; if that doesn't help, log out and back in (or restart the
          computer).
        </p>
      ) : access.nixos ? (
        <p>
          On NixOS, add these lines to your configuration (for example <code>configuration.nix</code>), run <code>sudo nixos-rebuild switch</code>, then
          unplug the pedal and plug it in again.
        </p>
      ) : access.canSetUp ? (
        <p>Linux only lets the Manager reach the pedal over USB once a rule allows it. Set it up once: the computer asks for your password.</p>
      ) : (
        <p>
          Linux only lets the Manager reach the pedal over USB once a rule allows it. Save these lines as <code>/etc/udev/rules.d/70-open-stomp.rules</code>{" "}
          (as root), run <code>sudo udevadm control --reload-rules</code>, then unplug the pedal and plug it in again.
        </p>
      )}
      {(access.nixos || (!access.canSetUp && !access.installed)) && (
        <div className="usb-access-code">
          <pre>{shown}</pre>
          <button className="button button-small" onClick={copy}>
            {copied ? "Copied" : "Copy"}
          </button>
        </div>
      )}
      {access.canSetUp && !access.installed && !result?.ok && (
        <div className="settings-buttons">
          <button className="button button-primary" disabled={working} onClick={() => void setUp()}>
            {working ? "Waiting for the password…" : "Set up USB access"}
          </button>
        </div>
      )}
      {result && <p className={result.ok ? "usb-access-ok" : "usb-access-bad"}>{result.text}</p>}
    </div>
  );
}
