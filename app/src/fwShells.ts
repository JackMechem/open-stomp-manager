// UI shells: what draws the pedal's screens. The pedal lists them (`shells`, Rust: fw_shell.rs, fw/shells.rs); Original is
// in every firmware and isn't in the list (number 0); the firmware's own shell (Experimental) can be removed and put back. Firmware without shells: `shells` is null, and its New Interface is
// a set of rows in Pedal Settings (fwParams.ts, those marked `newUi`).

import type { FwShell, FwShells, ShellFile } from "./fw";
import bigStage from "./assets/shells/big-stage.png";
import dashboard from "./assets/shells/dashboard.png";
import experimental from "./assets/shells/experimental.png";
import original from "./assets/shells/original.png";

export const ORIGINAL = 0;

/** The shell that draws the screens now. One that was stopped or can't run isn't it, though it may still be the choice:
 * the pedal shows Original then. */
export function activeShell(s: FwShells): number {
  const cur = s.list.find((x) => x.num === s.cur);
  return cur && canRun(cur) && !cur.off ? cur.num : ORIGINAL;
}

export const canRun = (s: FwShell) => s.state === "ok";

/** Why a shell isn't running, or null. */
export function shellNote(s: FwShell): string | null {
  switch (s.state) {
    case "ok":
      return s.off ? "Stopped because it failed." : null;
    case "older":
      return "Made for older firmware. It needs a newer version from its author.";
    case "newer":
      return "Made for newer firmware. Update the pedal's firmware to use it.";
    case "model":
      return "Not made for this pedal.";
    default:
      return "The pedal can't use it.";
  }
}

/** What the Manager knows of the project's own, by ID: a picture of Home, and what they are. */
export const KNOWN: Record<string, { picture: string; about: string }> = {
  "": { picture: original, about: "The interface the pedal starts with, and the one it shows when a shell fails. It's always there." },
  "os.new-interface": { picture: experimental, about: "Other screens for Home, the blocks and the lists, in five styles and 20 colour themes, with a quick menu and a Live view." },
  "open-stomp.stage": { picture: bigStage, about: "Large text to read from a distance: the preset, the scene, and what each footswitch does." },
  "open-stomp.dashboard": { picture: dashboard, about: "Everything at a glance: each block with its type or model, the tempo, the scenes and the footswitches." },
};

/** What the Library has: the firmware's own, then those the Manager comes with; `on`: the pedal's copy. */
export interface LibraryShell {
  id: string;
  name: string;
  author: string;
  version: number;
  size: number;
  settings: string[];
  on: FwShell | null;
  offer: "installed" | "install" | "update";
  /** Install: put back the firmware's own by its number, else sent from the Manager. */
  restore: number | null;
  blocked: string | null;
}

export function library(shells: FwShells, included: ShellFile[]): LibraryShell[] {
  const own = shells.list
    .filter((s) => s.factory)
    .map((s): LibraryShell => ({ ...s, version: s.ver, settings: s.settings.map((x) => x.name), on: s.hidden ? null : s, offer: s.hidden ? "install" : "installed", restore: s.num, blocked: null }));
  const more = included.map((f): LibraryShell => {
    const on = shells.list.find((s) => !s.factory && s.id === f.id) ?? null;
    return { ...f, on, offer: !on ? "install" : f.version > on.ver || on.state === "older" ? "update" : "installed", restore: null };
  });
  return [...own, ...more];
}

export const installedCount = (s: FwShells) => s.list.filter((x) => !x.factory).length;
export const isFull = (s: FwShells) => installedCount(s) >= s.most;

/** The shells in the order the page shows them: the firmware's own, then the installed ones by name. */
export const inOrder = (list: FwShell[]) => list.filter((s) => !s.hidden).sort((a, b) => Number(b.factory) - Number(a.factory) || a.name.localeCompare(b.name));
