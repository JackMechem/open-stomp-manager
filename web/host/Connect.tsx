// Connecting a pedal: a browser shows its own list of devices, and only after a click. Until there is a pedal, a card in
// the middle asks how; put away, it leaves a row at the top that brings it back.
// (Loaded after the app: it reads the app's state.)

import { useEffect, useState, useSyncExternalStore } from "react";
import { BluetoothIcon, UsbIcon, type Icon } from "@phosphor-icons/react";
import { invoke } from "./tauri";
import { closeBuilder, useBuilder } from "../../app/src/builder/store";
import { useFw } from "../../app/src/fw";
import { reconnecting } from "../../app/src/released";
import { openInstall, useInstall } from "../../app/src/install";
import { ANDROID, FROZEN_MIDI, can, canReturn, links, onDevices, pick, remembersUsb, type Pick } from "./devices";
import "./Connect.css";

/** Picked, and now the Rust side's to open. */
const WAITING = "Opening the connection…";
const LOOKING = "Looking for the pedal…";

interface Choice {
  what: Pick;
  label: string;
  text: string;
  icon?: Icon;
  there: boolean;
}
const MAIN: Choice[] = [
  { what: "usb", label: "USB Cable", text: "The pedal is plugged into this device.", icon: UsbIcon, there: can.serial },
  { what: "bluetooth", label: "Bluetooth", text: "No cable. Turn on Bluetooth on the pedal first.", icon: BluetoothIcon, there: can.ble || can.midi },
];
if (ANDROID) MAIN.reverse(); // (a phone: most likely without a cable)
const OTHER: Choice[] = [
  { what: "stock", label: "SORAN Firmware", text: "A pedal still on SORAN's own firmware, on its USB cable", there: can.midi },
  { what: "update", label: "Update Mode", text: "A pedal turned on with both footswitches held, to install firmware", there: can.hid },
];
const main = MAIN.filter((c) => c.there);
const other = OTHER.filter((c) => c.there);

export function Connect() {
  const count = useSyncExternalStore(onDevices, links);
  const installing = useInstall((s) => s.open);
  const inUpdate = useInstall((s) => s.device.state === "one" || s.device.state === "busy");
  const usbBusy = useFw((s) => s.usbBusy && !s.connected);
  const [note, setNote] = useState<{ text: string; busy: boolean } | null>(null);
  const building = useBuilder((s) => s.open);
  const [away, setAway] = useState(false);
  const [ready, setReady] = useState(false);
  // (Disconnect: nothing is asked until Connect, which is in the top bar)
  const released = useFw((s) => s.released);
  const gone = count === 0;

  // a USB pedal picked on an earlier visit, or one that restarts, comes back by itself: no question then
  useEffect(() => {
    setNote(null);
    setReady(false);
    if (!gone) return setAway(false);
    if (released) return;
    let on = true;
    // (after Connect: a pedal over Bluetooth comes back too)
    const known = reconnecting() && canReturn();
    void remembersUsb().then((it) => setTimeout(() => on && setReady(true), known ? 8000 : it ? 4000 : 0));
    return () => void (on = false);
  }, [gone, released]);
  const text = note?.busy ? note.text : null;
  useEffect(() => {
    if (text !== WAITING && text !== LOOKING) return;
    const why =
      text === WAITING && FROZEN_MIDI
        ? "The pedal hasn't connected. If it was connected to this Mac again since the browser started, the browser is still using the old connection: quit the browser completely, open it again and try once more. Also close other pages and programs that use the pedal."
        : text === WAITING
        ? "The pedal hasn't connected. Check that no other program or device is using it, reload this page and try again."
        : "No pedal on SORAN's firmware was found. Check its cable and close other programs that use it, then try again.";
    const t = setTimeout(() => setNote({ text: why, busy: false }), text === WAITING ? 20000 : 10000);
    return () => clearTimeout(t);
  }, [text]);
  useEffect(() => {
    if (usbBusy) setNote({ text: "Another program has the pedal open. Close it (another Open Stomp Manager?), and this page connects by itself.", busy: false });
  }, [usbBusy]);
  const asking = gone && ready && !inUpdate && !installing && !away && !building;
  useEffect(() => {
    if (!asking) return;
    const esc = (e: KeyboardEvent) => e.key === "Escape" && setAway(true);
    document.addEventListener("keydown", esc);
    return () => document.removeEventListener("keydown", esc);
  }, [asking]);
  if (!gone || !ready || inUpdate || released) return null;

  const go = async (what: Pick) => {
    setNote({ text: "Choose the pedal in the browser's list.", busy: true });
    try {
      const got = await pick(what, (t) => setNote({ text: t, busy: true }));
      if (!got) setNote({ text: "No pedal was chosen. If yours isn't listed, check that it's on and that no other program or device is using it.", busy: false });
      else if (what === "update") {
        setNote(null);
        if (!installing) openInstall();
      } else {
        setNote({ text: what === "stock" ? LOOKING : WAITING, busy: true });
        // (Settings > Pedal > Connect Over follows: set to the other way, it would keep this one from connecting)
        if (what !== "stock") await invoke("fw_set_via", { via: what });
      }
    } catch (e) {
      setNote({ text: `That didn't work: ${(e as Error).message}`, busy: false });
    }
  };
  const status = (
    <p className={`web-connect-note ${note?.busy ? "is-busy" : ""}`} role="status">
      {note?.text}
    </p>
  );

  // (the Install page has its own steps, and needs a pedal in update mode: not covered)
  if (installing)
    return (
      <div className="web-bar">
        <strong>Connect a pedal</strong>
        {[...main, ...other].map((c) => (
          <button key={c.what} className="button button-small" title={c.text} disabled={note?.busy} onClick={() => void go(c.what)}>
            {c.label}
          </button>
        ))}
        {status}
      </div>
    );
  if (away || building)
    return (
      <div className="web-bar">
        <span>No pedal connected</span>
        <button className="button button-small button-primary" onClick={() => (closeBuilder(), setAway(false))}>
          Connect a Pedal
        </button>
      </div>
    );
  return (
    <div className="web-connect-back">
      <div className="web-connect" role="dialog" aria-modal="true" aria-labelledby="web-connect-title">
        <h2 id="web-connect-title">Connect Your Pedal</h2>
        <p>How do you want to connect?</p>
        <div className="web-connect-main">
          {main.map((c, i) => (
            <button key={c.what} autoFocus={i === 0} disabled={note?.busy} onClick={() => void go(c.what)}>
              {c.icon && <c.icon size={28} aria-hidden />}
              <span>
                <strong>{c.label}</strong>
                <small>{c.text}</small>
              </span>
            </button>
          ))}
        </div>
        {status}
        {other.length > 0 && (
          <div className="web-connect-other">
            <span>Not running Open Stomp yet?</span>
            {other.map((c) => (
              <button key={c.what} className="button button-small" title={c.text} disabled={note?.busy} onClick={() => void go(c.what)}>
                {c.label}
              </button>
            ))}
          </div>
        )}
        <button className="web-connect-skip" onClick={() => setAway(true)}>
          Look Around Without a Pedal
        </button>
      </div>
    </div>
  );
}
