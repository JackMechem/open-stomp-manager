// Pedal Settings › Doom: sends the game (Rust: fw/doom.rs) to the pedal's memory and starts it. While it runs the pedal
// answers nothing else, so DoomRunning takes the place of the pages (CustomFirmware.tsx).

import { FolderOpenIcon, StopIcon } from "@phosphor-icons/react";
import { open } from "@tauri-apps/plugin-dialog";
import { ask } from "../dialogs";
import { fwJob, useFw, useFwField } from "../fw";
import "./FwDoom.css";

/** The first firmware build that takes it. */
export const DOOM_BUILD = 189;

const CONTROLS: [string, string][] = [
  ["Left footswitch", "Walk"],
  ["Right footswitch", "Tap: open or use. Hold: walk backwards"],
  ["Turn the edit knob", "Look around"],
  ["Press the edit knob", "Shoot"],
  ["Hold the right footswitch and turn the edit knob", "Change weapon"],
  ["Both footswitches held", "Menu"],
];
const BUTTONS: [string, string][] = [
  ["HOME", "Menu"],
  ["The first seven block buttons", "Weapons 1 to 7"],
];
const MENU: [string, string][] = [
  ["In the menu", "Turn the edit knob to choose, press it to select"],
  ["When the game asks yes or no", "Edit knob: yes. Footswitch: no"],
];

function Controls() {
  // (the Tiny Stomp has neither HOME nor block buttons)
  const tiny = useFwField((f) => Number(f.model) || 0) === 3;
  return (
    <table className="fw-doom-controls">
      <caption>Controls</caption>
      <tbody>
        {[...CONTROLS, ...(tiny ? [] : BUTTONS), ...MENU].map(([what, does]) => (
          <tr key={what}>
            <th scope="row">{what}</th>
            <td>{does}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

const play = async () => {
  const path = await open({ title: "Choose a Doom Game File", multiple: false, directory: false, filters: [{ name: "Doom game file", extensions: ["wad", "WAD"] }] });
  if (typeof path !== "string") return;
  const yes = await ask({
    title: "Play Doom?",
    text: "The loop in the looper is erased, and changes to the preset you haven't saved are lost when the pedal restarts after the game. Your presets, models and settings stay.",
    yes: "Play",
  });
  if (yes) fwJob({ type: "doom", path });
};

export default function FwDoom() {
  const busy = useFw((s) => s.busy != null);
  const usb = useFw((s) => s.transport === "usb");
  return (
    <section className="settings-group fw-doom">
      <div className="settings-group-head">
        <h3>Doom</h3>
        <p>Play Doom on the pedal. It is only in the pedal's memory: quit the game, or switch the pedal off and on, and Open Stomp is back.</p>
      </div>
      <p>
        You need the game's data, a <b>.wad</b> file: <b>doom1.wad</b> from the free shareware version, or the one from a copy you own (up to 15 MB). Sending it takes about half a minute for the shareware version.
      </p>
      <p>Your guitar keeps playing, with the game's sound effects over it. The pedal's volume knob sets both. There is no music, and saved games are gone once the pedal restarts.</p>
      {!usb && <p className="fw-note">Connect the pedal with a USB cable to play. It isn't possible over Bluetooth.</p>}
      <div className="settings-buttons">
        <button className="button button-primary" disabled={busy || !usb} onClick={() => void play()}>
          <FolderOpenIcon size={15} /> Choose Game File…
        </button>
      </div>
      <Controls />
    </section>
  );
}

/** Instead of the pages, while the game runs. */
export function DoomRunning() {
  const busy = useFw((s) => s.busy != null);
  return (
    <div className="fw-page">
      <header className="fw-head">
        <div>
          <h2 className="fw-title">Doom Is Running</h2>
          <p className="fw-sub">The Manager can't show or change anything on the pedal until the game ends. Quit from the game's menu, or stop it here: the pedal then restarts into Open Stomp.</p>
        </div>
      </header>
      <section className="settings-group fw-doom">
        <div className="settings-buttons">
          <button className="button" disabled={busy} onClick={() => fwJob({ type: "doomStop" })}>
            <StopIcon size={15} /> Stop Doom
          </button>
        </div>
        <p className="fw-note">If the screen stays black after the game, switch the pedal off and on.</p>
        <Controls />
      </section>
    </div>
  );
}
