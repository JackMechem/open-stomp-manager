// Custom firmware, build 92: the level meters. While Settings > Display > Level meters is on, the status line has
// ` lv=<in>,<out>,<play>,<loop>,<drums>` and ` lvb=<inst>:<in>:<out>,...` (the chain's blocks in order): the pedal's
// display values in dBFS, whole numbers, -99 for silence. Bars run from -48 to 0 dBFS, green below -12, yellow to -3,
// red above, as on the pedal's screen.

import { useRef } from "react";

/** The bottom of a bar (dBFS). */
export const METER_FLOOR = -48;
/** The colour bands' edges (dBFS). */
export const METER_YELLOW = -12;
export const METER_RED = -3;

export interface Levels {
  in: number;
  out: number;
  play: number;
  loop: number;
  drums: number;
}

/** `lv=`: null when absent (meters off, or a firmware without them) or malformed. */
export function parseLv(text: string | undefined): Levels | null {
  if (!text) return null;
  const v = text.split(",").map(Number);
  if (v.length < 5 || v.slice(0, 5).some((x) => !Number.isFinite(x))) return null;
  return { in: v[0], out: v[1], play: v[2], loop: v[3], drums: v[4] };
}

/** `lvb=`: each chain instance's input and output (by the `chain` command's names: `delay`, `drive2`). */
export function parseLvb(text: string | undefined): Map<string, [number, number]> | null {
  if (!text) return null;
  const out = new Map<string, [number, number]>();
  for (const part of text.split(",")) {
    const [id, a, b] = part.split(":");
    const i = Number(a);
    const o = Number(b);
    if (id && Number.isFinite(i) && Number.isFinite(o)) out.set(id, [i, o]);
  }
  return out;
}

/** `bdsp=` (firmware build 185): what each chain block takes of the DSP, in %, by its instance number. 0: off, or not
 *  measured yet. Null when absent. */
export function parseBlockDsp(text: string | undefined): Map<number, number> | null {
  if (!text) return null;
  const out = new Map<number, number>();
  for (const part of text.split(",")) {
    const [id, tenths] = part.split(":").map(Number);
    if (Number.isFinite(id) && Number.isFinite(tenths)) out.set(id, tenths / 10);
  }
  return out;
}

/** "38%", "2.4%". */
export const blockDspText = (pct: number) => `${pct < 10 ? pct.toFixed(1) : Math.round(pct)}%`;

/** 0..1 up a bar. */
export const meterFrac = (db: number) => Math.max(0, Math.min(1, (db - METER_FLOOR) / -METER_FLOOR));

export const meterZone = (db: number) => (db > METER_RED ? "red" : db >= METER_YELLOW ? "yellow" : "green");

/** "-12 dBFS", "silent". */
export const meterText = (db: number | null) => (db == null ? "" : db <= -99 ? "silent" : `${Math.round(db)} dBFS`);

/**
 * A peak-hold marker for a meter: the highest level for a second, then falling at 20 dB/s (as the pedal's bars
 * release). Call it on every status line (5 a second over USB) so it falls while the level stays put.
 */
export function usePeakHold(db: number | null): number | null {
  const r = useRef({ peak: -99, at: 0, last: 0 });
  const now = performance.now();
  const s = r.current;
  if (db == null) {
    r.current = { peak: -99, at: 0, last: now };
    return null;
  }
  if (db >= s.peak) r.current = { peak: db, at: now, last: now };
  else if (now - s.at > 1000) r.current = { ...s, peak: Math.max(db, s.peak - (20 * (now - Math.max(s.last, s.at + 1000))) / 1000), last: now };
  return r.current.peak;
}
