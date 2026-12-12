// Display text shared by several components.

import type { ModuleKey } from "./types";

/** What each block is called in the app (the pedal's own labels are all caps). */
export const MODULE_NAMES: Record<ModuleKey, string> = {
  gate: "Gate",
  odfx: "Drive/FX",
  amp: "Amp",
  cab: "Cab",
  eq: "EQ",
  mod: "Mod",
  delay: "Delay",
  reverb: "Reverb",
  wah: "Wah",
  split: "Split",
  loop: "Looper",
  drum: "Drums",
};

/** Abbreviations that stay in capitals. */
const KEEP = new Set(["EQ", "NAM", "IR", "FX", "OD", "BPM", "AR", "NR", "USB", "MIDI", "LFO", "DI"]);

/**
 * "GAIN BOOST" → "Gain Boost". The library names parameters and options the way the pedal's display
 * does, in capitals; words already in mixed case are left alone.
 */
export function titleCase(s: string) {
  return s.replace(/[A-Za-z0-9]+/g, (w) => (KEEP.has(w) || /[a-z]/.test(w) ? w : w[0] + w.slice(1).toLowerCase()));
}

/** Pages of the user guide on open-stomp.dev. */
export const DOCS = "https://open-stomp.dev/manager/";
