// What is where in the pedal's flash memory (16 MB), for Pedal Settings › Storage. The places are the firmware's
// (drivers/slots.h, presets.h, fxstore.h, shellstore.h, flash.h) and what an update writes is what the flasher checks
// (open-stomp-flash, gate.rs). The pedal tells which slots are used; for effects and shells only how many.

import type { FwPool, FwShells, FwSlotAt, FxModule, FxStore } from "./fw";
import code from "./fwCodeMap.json";

/** What the firmware's code space holds, from its build (scripts/codemap.mjs). */
export { code as codeMap };

export const FLASH = 0x100_0000;
export const SQUARE = 0x1_0000;
const KB = 1024;

export type AreaId = "startup" | "firmware" | "nam" | "ir" | "presets" | "effects" | "shells" | "pool" | "settings" | "leftover" | "empty";
export type View = "stored" | "openstomp" | "official";

/** A piece of the flash: one slot, or a stretch with one use. used null: not known (yet). */
export interface Piece {
  at: number;
  len: number;
  area: AreaId;
  used: boolean | null;
  label: string;
  /** Drawn in this area's colour (shared storage: what is in it). */
  look?: AreaId;
}

export const AREAS: { id: AreaId; name: string }[] = [
  { id: "firmware", name: "Firmware" },
  { id: "nam", name: "NAM Models" },
  { id: "ir", name: "IRs" },
  { id: "presets", name: "Presets" },
  { id: "effects", name: "Installed Effects" },
  { id: "shells", name: "Installed Shells" },
  { id: "pool", name: "Effects and Shells" },
  { id: "settings", name: "Settings" },
  { id: "startup", name: "Startup and Update Mode" },
  { id: "leftover", name: "SORAN's Old Firmware" },
  { id: "empty", name: "Empty" },
];

/** Slot i of n (0-based) at its place; the ones past the pedal's own count (older firmware) are left out. */
const namPlace = (i: number) => (i < 10 ? 0xee_0000 + i * 16 * KB : i < 50 ? 0x20_0000 + (i - 10) * 16 * KB : 0x43_0000 + (i - 50) * 16 * KB);
const irPlace = (i: number) => (i < 10 ? 0xf0_8000 + i * 32 * KB : i < 50 ? 0x2a_0000 + (i - 10) * 32 * KB : 0x4f_8000 + (i - 50) * 32 * KB);
const presetAt = (i: number) => (i < 20 ? 0xf6_0000 + i * 4 * KB : 0x3e_0000 + (i - 20) * 4 * KB);
const EFFECTS = { at: 0x70_0000, place: 32 * KB };
const SHELLS = { at: 0x90_0000, place: 128 * KB };

const SHELLS_END = 0xa8_0000;

/** Below here SORAN's official firmware file filled the flash; what Open Stomp doesn't use still holds that. */
const STOCK_END = 0xee_0000;

export interface Stored {
  /** 1 Dual Stomp, 2 Lite, 3 Tiny Stomp (0: not known). */
  model: number;
  namSlots: (string | null)[];
  irSlots: (string | null)[];
  presets: (string | null)[];
  fxStore: FxStore | null;
  shells: FwShells | null;
  /** Shared storage, sector by sector; null: older firmware, or not read yet. */
  pool: FwPool | null;
  modules: FxModule[];
  namAt: (FwSlotAt | null)[];
  irAt: (FwSlotAt | null)[];
}

/** Build 195: the slots are in the pool too (it starts at their first). */
export const holdsAll = (p: FwPool) => p.base < 0x70_0000;

export const poolFree = (p: FwPool) => [...p.map].filter((c) => c === ".").length * p.step;
/** What an item in shared storage is. */
export type StoredWhat = "effect" | "shell" | "nam" | "ir" | "filter";
/** One in shared storage: its first sector, how many it takes, its file's size. kind: an effect's (FxModule.kind), else null. */
export interface StoredItem {
  what: StoredWhat;
  at: number;
  n: number;
  bytes: number;
  name: string;
  kind: number | null;
}

/** What is where. The pedal's map says only "an effect", "a shell"; it lists both in the order they are stored in, so with their
 * sizes each has its place. The slots' places it says itself. (A map from before the last install: what doesn't fit it is left
 * without a name.) */
export function inStorage(pool: FwPool, { modules, shells, namSlots, irSlots, namAt, irAt }: Pick<Stored, "modules" | "shells" | "namSlots" | "irSlots" | "namAt" | "irAt">): StoredItem[] {
  const { base, step, map } = pool;
  const placed = new Map<number, StoredItem>();
  const place = (what: StoredWhat, c: string, from: number, bytes: number, name: string) => {
    const at = Math.floor((from - base) / step), n = Math.ceil((((from - base) % step) + bytes) / step);
    if (bytes > 0 && at >= 0 && map.slice(at, at + n) === c.repeat(n)) placed.set(at, { what, at, n, bytes, name, kind: null });
  };
  if (holdsAll(pool)) {
    namAt.forEach((p, i) => {
      if (!p) return;
      place("nam", "n", p.at, p.bytes, namSlots[i] ?? `Model ${i + 1}`);
      place("filter", "l", p.lightAt, p.lightBytes, namSlots[i] ?? `Model ${i + 1}`);
    });
    irAt.forEach((p, i) => p && place("ir", "i", p.at, p.bytes, irSlots[i] ?? `IR ${i + 1}`));
  }
  const left = {
    e: modules.filter((m) => m.where === "installed").map((m) => ({ bytes: m.size, name: m.name, kind: m.kind as number | null })),
    s: (shells?.list ?? []).filter((x) => !x.factory).map((x) => ({ bytes: x.size, name: x.name, kind: null as number | null })),
  };
  const out: StoredItem[] = [];
  for (let at = 0; at < map.length; ) {
    const c = map[at];
    const known = placed.get(at);
    if (known) {
      out.push(known);
      at += known.n;
      continue;
    }
    if (c === "n" || c === "i" || c === "l") {
      let n = 1;
      while (map[at + n] === c && !placed.has(at + n)) n++;
      out.push({ what: c === "n" ? "nam" : c === "i" ? "ir" : "filter", at, n, bytes: n * step, name: c === "n" ? "A model" : c === "i" ? "An IR" : "A fitted filter", kind: null });
      at += n;
      continue;
    }
    if (c !== "e" && c !== "s") {
      at++;
      continue;
    }
    let run = 1;
    while (map[at + run] === c) run++;
    const x = left[c][0], n = x ? Math.ceil((x.bytes + 64) / step) : 0;
    if (x && n <= run) {
      left[c].shift();
      out.push({ what: c === "e" ? "effect" : "shell", at, n, ...x });
      at += n;
    } else {
      out.push({ what: c === "e" ? "effect" : "shell", at, n: run, bytes: run * step, name: c === "e" ? "An effect" : "A shell", kind: c === "e" ? 0 : null });
      at += run;
    }
  }
  return out;
}

/** Builds 194 and 195: the stretch of the flash an item at this address stays inside, what one place was before. */
const stretch = (at: number) =>
  (at >= 0x20_0000 && at < 0x2a_0000) || (at >= 0x43_0000 && at < 0x4f_8000) || (at >= 0xee_0000 && at < 0xf0_8000) ? 0x4000 : at >= 0x90_0000 && at < 0xa8_0000 ? 0x2_0000 : 0x8000;

/** How many more effects of this size fit in the gaps. Builds 194 and 195 keep an item inside the old places' edges, later ones don't. */
export function roomFor(pool: FwPool, bytes: number, build: number | null): number {
  const { base, step, map } = pool;
  const n = Math.ceil((bytes + 64) / step);
  let count = 0;
  for (let at = 0, block = 0; at < map.length; at += block) {
    // (an effect in the shells' part stays inside 32 KB too)
    block = (build ?? 0) >= 196 ? map.length : Math.min(stretch(base + at * step), 0x8000) / step;
    for (const gap of map.slice(at, at + block).match(/\.+/g) ?? []) count += Math.floor(gap.length / n);
  }
  return count;
}

export const shellsUsed = (s: FwShells) => s.list.filter((x) => !x.factory).length;

/** Shared storage: the sectors as the pedal tells them, neighbours that hold the same joined. */
function inPool(pool: FwPool, s: Stored): Piece[] {
  const { base, step, map } = pool;
  if (holdsAll(pool)) {
    const what: Record<StoredWhat, [AreaId, string]> = { effect: ["effects", "Effect"], shell: ["shells", "Shell"], nam: ["nam", "NAM model"], ir: ["ir", "IR"], filter: ["nam", "Fitted filter for"] };
    const items: Piece[] = inStorage(pool, s).map((x) => ({ at: base + x.at * step, len: x.n * step, area: "pool", used: true, look: what[x.what][0], label: `${what[x.what][1]} ${x.name}` }));
    const rest = [...map.matchAll(/\.+|r+/g)].map((m): Piece => {
      const free = m[0][0] === ".";
      return { at: base + m.index * step, len: m[0].length * step, area: "pool", used: !free, look: free ? undefined : "settings", label: free ? "Free, for models, IRs, effects and shells" : "Kept for lists and the shells' settings" };
    });
    return [...items, ...rest];
  }
  const kinds: Record<string, { used: boolean; label: string; look?: AreaId }> = {
    e: { used: true, look: "effects", label: s.fxStore ? `Installed effects: ${s.fxStore.used} in all` : "Installed effects" },
    s: { used: true, look: "shells", label: s.shells ? `Installed shells: ${shellsUsed(s.shells)} in all` : "Installed shells" },
    r: { used: true, look: "settings", label: "The lists of effects and shells, and the shells' settings" },
    ".": { used: false, label: "Free, for effects and shells" },
  };
  return [...map.matchAll(/(.)\1*/g)].map((m) => ({ at: base + m.index * step, len: m[0].length * step, area: "pool", ...kinds[m[1]] }));
}

export function pieces(s: Stored): Piece[] {
  // each model's startup code runs its own copy of the firmware: the Tiny Stomp's the second
  const app = (at: number, mine: boolean): Piece[] => {
    const label = mine ? "The firmware's code, the copy this pedal runs" : "The firmware's code again, for the other models";
    return [
      { at, len: code.code.used, area: "firmware", used: true, label },
      { at: at + code.code.used, len: 0x4_0000 - code.code.used, area: "firmware", used: false, label: "Room for the firmware's code to grow" },
    ];
  };
  const out: Piece[] = [
    { at: 0, len: 0x3_e000, area: "startup", used: true, label: "The pedal's startup code, its own data and update mode" },
    { at: 0x3_e000, len: 0x2000, area: "firmware", used: true, label: "The version number an update writes" },
    ...app(0x4_0000, s.model !== 3),
    ...app(0x8_0000, s.model === 3),
    { at: 0xc_0000, len: 0x4_0000, area: "firmware", used: true, label: "The firmware's menus, fonts and built-in effects" },
    { at: 0x18_0000, len: 0x1_0000, area: "startup", used: true, label: "A spare copy of update mode" },
    { at: 0xf5_8000, len: 0x8000, area: "settings", used: true, label: "Pedal settings" },
  ];
  const slots = (list: (string | null)[], area: AreaId, len: number, place: (i: number) => number, what: string) =>
    list.slice(0, 100).forEach((name, i) => out.push({ at: place(i), len, area, used: name != null, label: `${what} ${i + 1}: ${name ?? "Empty"}` }));
  if (!s.pool || !holdsAll(s.pool)) {
    slots(s.namSlots, "nam", 16 * KB, namPlace, "NAM");
    slots(s.irSlots, "ir", 32 * KB, irPlace, "IR");
  }
  slots(s.presets, "presets", 4 * KB, presetAt, "Preset");
  // (their first place holds a list; which of the others are used the pedal doesn't tell: shown from the start)
  const store = (area: AreaId, { at, place }: { at: number; place: number }, used: number, most: number, places: number, what: string) => {
    out.push({ at, len: place, area, used: true, label: `The list of ${what}` });
    for (let i = 1; i < places; i++) out.push({ at: at + i * place, len: place, area, used: i <= used, label: `Installed ${what}: ${used} of ${most}` });
  };
  if (s.pool) out.push(...inPool(s.pool, s));
  else if (s.fxStore?.big != null) out.push({ at: EFFECTS.at, len: SHELLS_END - EFFECTS.at, area: "pool", used: false, label: "Installed effects and shells" });
  else {
    if (s.fxStore) store("effects", EFFECTS, s.fxStore.used, s.fxStore.places, 64, "effects");
    if (s.shells) store("shells", SHELLS, shellsUsed(s.shells), s.shells.most, s.shells.most + 2, "shells");
  }
  out.sort((a, b) => a.at - b.at);
  const all: Piece[] = [];
  let at = 0;
  const gap = (to: number) => {
    if (to <= at) return;
    if (at < STOCK_END) all.push({ at, len: to - at, area: "leftover", used: true, label: at >= 0xe4_0000 ? "Left over from SORAN's firmware: your own IRs from it are here, so Open Stomp never writes to it" : "Left over from SORAN's firmware, not used by Open Stomp" });
    else all.push({ at, len: to - at, area: "empty", used: false, label: "Empty" });
  };
  for (const p of out) {
    gap(p.at);
    all.push(p);
    at = p.at + p.len;
  }
  gap(FLASH);
  return all;
}

/** Whether flashing a file of that kind writes there. Both also write the version number. */
export function written(view: View, at: number): boolean {
  if (view === "stored") return false;
  return (at >= 0x3_e000 && at < 0x10_0000) || (view === "official" && at >= 0x4_0000 && at < STOCK_END);
}

/** Written over although it holds something of the player's. */
export const lost = (view: View, p: Piece) => written(view, p.at) && p.area !== "firmware" && p.area !== "startup" && p.area !== "leftover" && p.area !== "empty";

/** The pieces cut at the squares' edges, neighbours that look the same joined. */
export function drawn(list: Piece[], view: View) {
  const out: { square: number; from: number; to: number; area: AreaId; look: AreaId; used: boolean; written: boolean }[] = [];
  for (const p of list)
    for (let at = p.at; at < p.at + p.len; ) {
      const square = Math.floor(at / SQUARE);
      const end = Math.min(p.at + p.len, (square + 1) * SQUARE);
      const d = { square, from: (at % SQUARE) / SQUARE, to: (end - square * SQUARE) / SQUARE, area: p.area, look: p.look ?? p.area, used: p.used === true, written: written(view, at) && (p.area === "firmware" || lost(view, p)) };
      const last = out[out.length - 1];
      if (last && last.square === square && last.area === d.area && last.look === d.look && last.used === d.used && last.written === d.written) last.to = d.to;
      else out.push(d);
      at = end;
    }
  return out;
}

/** The size and what is used of it, per area. */
export function totals(list: Piece[]) {
  const t = new Map<AreaId, { size: number; used: number }>();
  for (const p of list) {
    const x = t.get(p.area) ?? { size: 0, used: 0 };
    t.set(p.area, { size: x.size + p.len, used: x.used + (p.used ? p.len : 0) });
  }
  return t;
}

export function size(bytes: number): string {
  if (bytes >= 1024 * 1024) return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
  return bytes >= 10 * 1024 || bytes === 0 ? `${Math.round(bytes / 1024)} KB` : `${(bytes / 1024).toFixed(1)} KB`;
}

/** The `mods` reply: "sandbox=on code=6676/53696 ram=32768/4194304 fails=0 mod=ready:Chorus,6676,32768,loads=1 ...". */
export function parseMods(line: string | null) {
  const of = (k: string) => line?.match(new RegExp(`(?:^| )${k}=(\\d+)/(\\d+)`))?.slice(1).map(Number) as [number, number] | undefined;
  const code = of("code"), ram = of("ram");
  if (!line || !code || !ram) return null;
  const loaded = [...line.matchAll(/ (\w+)=ready:([^ ,]*),(\d+),(\d+)/g)].map((m) => ({ slot: m[1], name: m[2].replace(/_/g, " "), code: Number(m[3]), ram: Number(m[4]) }));
  return { code, ram, loaded };
}

export const hex = (at: number) => `0x${at.toString(16).toUpperCase().padStart(6, "0")}`;
