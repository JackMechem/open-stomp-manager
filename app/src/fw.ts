// Custom firmware: the Rust side (src-tauri/src/fw.rs) emits `fw` with its state whenever it changes
// and `fw-status` with every status line (5 a second over USB, 1 over Bluetooth). Jobs go back through `fw_job`.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useSyncExternalStore } from "react";
import { encode, INSTANCES, type InstId } from "./fwParams";

export type FwKind = "nam" | "ir";

/** What `loop` takes: v45 a (record / play / overdub), b (stop / play), undo, clear; build 140 the rest. */
export type LoopAction = "a" | "b" | "undo" | "clear" | "redo" | "half on" | "half off" | "rev on" | "rev off";

/** What didn't fit; `n`: another number each time. files: several (`bytes`: what all of them take). */
export interface NoRoom {
  n: number;
  what: "effect" | "shell" | "nam" | "ir" | "filter" | "files";
  name: string;
  bytes: number;
}

/** Something in the storage: an effect's or shell's number, or a slot (0-based). */
export interface StoredRef {
  what: "nam" | "ir" | "effect" | "shell";
  num: number;
}

/** What a saved preset (0-based) plays: slots (0-based) and installed effects' numbers. */
export interface PresetUse {
  preset: number;
  nam: number[];
  ir: number[];
  effects: number[];
}

/** A crash (or hang) the pedal has saved (fw/crashes.rs). */
export interface FwCrash {
  hang: boolean;
  build: number;
  ms: number;
  dsp: number | null;
  pc: string;
  text: string;
}

export interface FwState {
  /** Doom runs on the pedal (build 189): it answers nothing else until it restarts. */
  doom: boolean;
  connected: boolean;
  port: string | null;
  /** How it is connected: USB serial, or the Bluetooth tunnel (v48). */
  transport: "usb" | "bluetooth" | null;
  /** Parameter keys the firmware knows (its help reply). */
  keys: string[];
  namSlots: (string | null)[];
  irSlots: (string | null)[];
  presets: (string | null)[];
  settings: Record<string, number>;
  unsaved: string[];
  themes: string[];
  /** The theme in use: [role, RRGGBB or null for a block's own colour]. */
  themeColors: { name: string; colors: [string, string | null][] } | null;
  /** The MIDI CC maps (v55): the global map's entries, then the current preset's. */
  ccMap: CcEntry[];
  /** The names a CC may drive (empty: the firmware has no CC maps). */
  ccTargets: string[];
  /** Firmware build 120: the loaded preset's Per Preset footswitches, left and right (null: not mapped); null: an
   * older build. */
  fsMap: (FsMapEntry | null)[] | null;
  usbNam: string | null;
  usbIr: string | null;
  /** The `version` reply (build 63 on): "0.9.0 build 64 model=1"; null from older firmware. */
  version: string | null;
  /** Why the Screen page can't mirror the pedal's screen (Bluetooth, build before 64, no framebuffer). */
  screenNote: string | null;
  /** The pedal's Settings › USB › Screen sharing is off (build 65 on: off by default). */
  screenDisabled: boolean;
  perf: string | null;
  bench: string | null;
  /** The `mods` reply (build 75): the loaded effects, their code space and memory; null: not asked, or older firmware. */
  mods: string | null;
  /** Shared storage: what each sector holds (`pool`; asked for by Storage); null: not asked, or older firmware. */
  pool: FwPool | null;
  console: { sent: boolean; text: string }[];
  /** Build 171: the saved crashes, the oldest first; null: older firmware, or not read yet. */
  crashes: FwCrash[] | null;
  /** Build 202: the pedal's update mode; null: older firmware, or not read yet. */
  loader: "ok" | "damaged" | "spare" | "other" | null;
  busy: string | null;
  progress: [number, number] | null;
  cancellable: boolean;
  /** noRoom: it was refused, or a part of it, because the storage is full. */
  message: { text: string; error: boolean; noRoom?: NoRoom | null } | null;
  /** What a bulk import of these packs would do (previewPacks), until it runs or is closed. */
  packPreview: PackPreview | null;
  /** A data restore wrote to the pedal: it must be switched off and on before anything else (fwData.ts). */
  restartNeeded: boolean;
  /** The file name of the last data backup made this session. */
  lastDataBackup: string | null;
  /** A pedal's USB serial port was found but opening it was refused (Linux: the udev rules are missing). */
  usbDenied: boolean;
  /** Its port is open in another program (another Manager window, issue #52). */
  usbBusy: boolean;
  /** Disconnected by the user: the pedal is left alone until they connect again (released.ts). */
  released: boolean;
  /** Build 73: per NAM slot, whether its model has a fitted filter (null: empty or unreadable). Empty while unknown
   * (older build, Bluetooth). */
  namLight: (boolean | null)[];
  /** Build 195 (one storage for the slots, effects and shells): where each used slot is, as namSlots / irSlots; empty before it. */
  namAt: (FwSlotAt | null)[];
  irAt: (FwSlotAt | null)[];
  /** Build 195: the bytes free in all, and the largest file of each kind that can be saved now. */
  room: { free: number; fx: number; shell: number; nam: number; ir: number } | null;
  /** What each saved preset plays (`presetUses`); null: not asked, or not possible (Bluetooth). */
  presetUses: PresetUse[] | null;
  /** How long making the last fitted filter took here (seconds), once one was made this session. */
  lightSecs: number | null;
  /** Build 77: the effect modules on the pedal (`fxlist`, `fxinfo`); null: not read yet, or older firmware (the blocks'
   * types are then the fixed lists in fwParams.ts). */
  modules: FxModule[] | null;
  /** UI shells (`shlist`, `shinfo`, `shget`); null: not read yet, or firmware without them (its New Interface is in the
   * settings). fwShells.ts. */
  shells: FwShells | null;
  /** Build 140: the loop's waveform, 240 peaks 0-255 (empty: none). */
  loopWave: number[];
  /** The module store's room. */
  fxStore: FxStore | null;
}

/** A module's knob, in its own units (fw_fx.rs Knob). */
export interface FxKnob {
  name: string;
  lo: number;
  hi: number;
  def: number;
  /** 0..8: none, %, dB, Hz, ms, cents, semitones, ratio, list. */
  unit: number;
  /** 0 linear, 1 log. */
  taper: number;
  labels: string[];
}

/** An effect module on the pedal (`fxinfo`). */
export interface FxModule {
  i: number;
  /** Its id's number (osfx_number): what `fxdel` takes. */
  num: number;
  /** A preset's type value for it: a factory type's small number (also an installed module with a factory one's id,
   * which replaces it), else `num` (0x800000 and up). */
  val: number;
  /** 1 OD/FX, 5 Mod, 6 Delay, 7 Reverb. */
  kind: number;
  /** Bit 0: rings out; bit 1: stereo. */
  flags: number;
  ver: number;
  /** replaced: a factory module an installed one with its id plays instead of. */
  where: "factory" | "installed" | "hidden" | "replaced";
  size: number;
  /** Instructions per 32-sample block (0: not measured). */
  cost: number;
  id: string;
  name: string;
  author: string;
  knobs: FxKnob[];
}

export interface FxStore {
  count: number;
  used: number;
  places: number;
  /** Bytes free, the largest file a place takes, the module format and ABI the pedal runs (when it says). */
  free: number | null;
  max: number | null;
  format: number | null;
  abi: number | null;
  /** Shared storage: the largest file that can be installed now (an update too); `places` is then only a limit on how many. null:
   * older firmware, places of a fixed size. */
  big: number | null;
}

/** A slot's image in the flash, and its fitted filter (lightBytes 0: none). */
export interface FwSlotAt {
  at: number;
  bytes: number;
  lightAt: number;
  lightBytes: number;
}

/** One character for each `step` bytes of the flash from `base`: "." free, "e" an effect, "s" a shell, "r" kept for lists; build 195:
 * "n" a NAM model, "i" an IR, "l" a fitted filter, "x" something else's (the presets, what isn't used). */
export interface FwPool {
  base: number;
  step: number;
  map: string;
}

/** A .osfx file, read here before it is sent (fw_fx.rs FileInfo). */
export interface FxFile {
  format: number;
  abi: number;
  size: number;
  kind: number;
  flags: number;
  cost: number;
  name: string;
  id: string;
  author: string;
  version: number;
  num: number;
  knobs: FxKnob[];
  /** Why the pedal won't take it, or null. */
  blocked: string | null;
}

/** A setting a shell has (fw_shell.rs Setting). */
export interface ShellSetting {
  name: string;
  key: string;
  /** list: a value is a place in `labels` (an empty label isn't a choice). */
  kind: "list" | "switch" | "number";
  lo: number;
  hi: number;
  def: number;
  step: number;
  unit: string;
  labels: string[];
}

/** A UI shell on the pedal (`shinfo`). Its texts come from its author's file: show them as text only. */
export interface FwShell {
  num: number;
  /** Comes with the firmware. */
  factory: boolean;
  /** ... and was removed: in none of the pedal's lists until it is put back. */
  hidden: boolean;
  /** Stopped because it failed, until it is chosen again. */
  off: boolean;
  ver: number;
  size: number;
  /** "ok", "older", "newer" (made for older / newer firmware), "model" (not for this pedal). */
  state: string;
  id: string;
  name: string;
  author: string;
  settings: ShellSetting[];
}

export interface FwShells {
  most: number;
  max: number | null;
  format: number | null;
  abi: number | null;
  /** Shared storage: the largest file that fits now; null: older firmware. */
  big: number | null;
  /** The chosen shell's number (0: Original). */
  cur: number;
  list: FwShell[];
  /** The chosen shell's values, by key. */
  values: Record<string, number>;
}

/** A .osshell file, read here before it is sent (fw_shell.rs FileInfo). */
export interface ShellFile {
  size: number;
  name: string;
  id: string;
  author: string;
  version: number;
  models: number[];
  settings: string[];
  /** Why the pedal won't take it, or null. */
  blocked: string | null;
}

export interface CcEntry {
  preset: boolean;
  cc: number;
  /** null: the CC does nothing in this preset (silences the global entries). */
  target: string | null;
  /** The range, in percent of the target's own. */
  lo: number;
  hi: number;
  /** Build 120: its own MIDI channel, 1..16, or 0: the receive channel; null: an older build. */
  ch: number | null;
}

/** Build 117 (#57): a Per Preset footswitch's mapping: the setting it flips between two values. */
export interface FsMapEntry {
  key: string;
  first: number;
  second: number;
}

/** New model names for packs, by their place in PackPreview.packs (fw_pack.rs Renames). */
export type PackRenames = Record<string, string>;

export interface PackPreview {
  paths: string[];
  /** Each pack's own model name (the names the preview can change). */
  packs: string[];
  renames: PackRenames;
  /** skip: already on the pedal (in slot); dup: the same name as the earlier row `row` (1-based). */
  items: { display: string; name: string; kind: FwKind; action: "save" | "skip" | "dup" | "full"; slot: number | null; row: number | null }[];
  notes: string[];
}

export interface FwStatus {
  seq: number;
  fields: Record<string, string>;
}

export type FwJob =
  | { type: "refresh" }
  | { type: "import"; kind: FwKind; slot: number | null; path: string; name: string | null }
  | { type: "bulkImport"; paths: string[]; renames?: PackRenames }
  | { type: "previewPacks"; paths: string[]; renames?: PackRenames }
  | { type: "closePreview" }
  | { type: "delete"; kind: FwKind; slot: number }
  | { type: "renameSlot"; kind: FwKind; slot: number; name: string }
  | { type: "renameSlots"; kind: FwKind; items: { slot: number; name: string }[] }
  | { type: "deleteStored"; items: StoredRef[] }
  | { type: "presetUses" }
  | { type: "set"; key: string; value: string }
  /** The chain's blocks in order: a fixed chain's eight (v60e: and the Wah), or a free chain's (v58: up to 12; empty: clear it). */
  | { type: "chain"; order: string[] }
  /** v58: convert the preset's chain to free / fixed, or clear a free one. */
  | { type: "chainAction"; action: "free" | "fixed" | "clear" }
  | { type: "loadPreset"; preset: number }
  | { type: "savePreset"; preset: number; name: string }
  | { type: "newPreset"; preset: number; free: boolean }
  | { type: "renamePreset"; preset: number; name: string }
  | { type: "deletePreset"; preset: number }
  | { type: "themeColor"; role: string; color: string }
  | { type: "themeCopy" }
  | { type: "btName"; name: string }
  /** 0-based (the pedal's scene 1..4). */
  | { type: "scene"; scene: number }
  /** The looper (v45): a record / play / overdub, b stop / play. */
  | { type: "loop"; action: LoopAction }
  /** Build 140, USB: the loop as a 48 kHz mono WAV file, and a WAV file as the loop (stopped). */
  | { type: "loopSave"; path: string }
  | { type: "loopLoad"; path: string }
  /** Doom with the game's data (a WAD), by USB; doomStop restarts the pedal. */
  | { type: "doom"; path: string }
  | { type: "doomStop" }
  /** The drum machine (v51): start / stop. */
  | { type: "drums"; on: boolean }
  /** The tuner (v39). */
  | { type: "tuner"; on: boolean }
  /** The CC maps (v55): `cc set|del|clear|learn ...`. */
  | { type: "cc"; line: string }
  /** Build 120: the loaded preset's Per Preset footswitches: `set l|r <key> <1st> <2nd>`, `clear l|r`. */
  | { type: "fsMap"; line: string }
  /** Settings > Buttons (v56): `btn learn <action>|off`, `btn reset`. */
  | { type: "btn"; line: string }
  // firmware #98 (build 163): an Amp's Normalize (its model's level): `normalize <amp> learn|stop|<dB>`
  | { type: "normalize"; amp: 1 | 2; action: string }
  | { type: "ui"; action: string; count: number | null }
  | { type: "perf" }
  | { type: "mods" }
  | { type: "pool" }
  | { type: "bench"; steps: number }
  | { type: "console"; line: string }
  | { type: "crashes" }
  | { type: "crashesClear" }
  | { type: "loaderRepair" }
  | { type: "clearMessage" }
  | { type: "dataBackup" }
  | { type: "dataRestore"; path: string; allowOther: boolean }
  | { type: "presetExport"; preset: number; path: string }
  | { type: "presetExportAll"; path: string }
  | { type: "presetImport"; path: string; mode: { type: "empty" } | { type: "same" } | { type: "at"; preset: number }; confirm: boolean }
  /** Build 73, USB: make a NAM slot's fitted filter (the Amp's Fitted Filter engine), or every missing one. */
  | { type: "makeLight"; slot: number }
  | { type: "makeLightAll" }
  /** Build 77: effect modules: install a .osfx file (`fxput`), delete / hide one (`fxdel`), show the factory ones again. */
  | { type: "fxInstall"; path: string }
  | { type: "fxDelete"; num: number }
  | { type: "fxRestore"; num?: number }
  /** UI shells: install a .osshell file (`shput`), remove one (`shdel`), choose one (`shsel`; 0: Original), set one up. */
  | { type: "shellInstall"; path: string }
  /** One the Manager comes with; the firmware's own, after it was removed. */
  | { type: "shellAdd"; id: string }
  | { type: "shellRestore"; num: number }
  | { type: "shellDelete"; num: number }
  | { type: "shellUse"; num: number }
  | { type: "shellSet"; num: number; key: string; value: number };

const EMPTY: FwState = {
  doom: false,
  connected: false,
  port: null,
  transport: null,
  keys: [],
  namSlots: [],
  irSlots: [],
  presets: [],
  settings: {},
  unsaved: [],
  themes: [],
  themeColors: null,
  ccMap: [],
  ccTargets: [],
  fsMap: null,
  usbNam: null,
  usbIr: null,
  version: null,
  screenNote: null,
  screenDisabled: false,
  perf: null,
  bench: null,
  mods: null,
  pool: null,
  console: [],
  crashes: null,
  loader: null,
  busy: null,
  progress: null,
  cancellable: false,
  message: null,
  packPreview: null,
  restartNeeded: false,
  lastDataBackup: null,
  usbDenied: false,
  usbBusy: false,
  released: false,
  namLight: [],
  namAt: [],
  irAt: [],
  room: null,
  presetUses: null,
  lightSecs: null,
  modules: null,
  fxStore: null,
  shells: null,
  loopWave: [],
};

let fw: FwState = EMPTY;
let status: FwStatus = { seq: 0, fields: {} };
const listeners = new Set<() => void>();
const notify = () => listeners.forEach((l) => l());
const subscribe = (l: () => void) => {
  listeners.add(l);
  return () => listeners.delete(l);
};

/** Over Bluetooth: the changes made here that the pedal hasn't confirmed, shown in place of what it last said (a list
 * being read can hold them up for some seconds, and the knobs went back meanwhile). */
const unconfirmed = new Map<string, { value: number; until: number }>();
const HOLD_MS = 12000;
let fwSaid: FwState = EMPTY;
let statusSaid: FwStatus = status;
let showing: ReturnType<typeof setTimeout> | undefined;

function show() {
  fw = fwSaid;
  status = statusSaid;
  for (const [key, { value, until }] of unconfirmed) {
    const text = statusSaid.fields[key];
    const said = text != null ? parseFloat(text) : fwSaid.settings[key];
    // (the status line has three decimals)
    if (Date.now() > until || (said != null && Math.abs(said - value) < 0.002)) {
      unconfirmed.delete(key);
      continue;
    }
    if (text != null) {
      if (status === statusSaid) status = { ...statusSaid, fields: { ...statusSaid.fields } };
      status.fields[key] = value.toFixed(3);
    }
    if (fwSaid.settings[key] != null) {
      if (fw === fwSaid) fw = { ...fwSaid, settings: { ...fwSaid.settings } };
      fw.settings[key] = value;
    }
  }
  notify();
}

function hold(key: string, value: number) {
  if (fwSaid.transport !== "bluetooth") return;
  unconfirmed.set(key, { value, until: Date.now() + HOLD_MS });
  // (not for every step of a drag: the knob itself shows those)
  showing ??= setTimeout(() => {
    showing = undefined;
    show();
  }, 100);
}

listen<FwState>("fw", ({ payload }) => {
  // (gone, or a change was refused: what the pedal says counts)
  if (!payload.connected || (payload.message?.error && payload.message.text !== fwSaid.message?.text)) unconfirmed.clear();
  fwSaid = payload;
  show();
});
listen<FwStatus>("fw-status", ({ payload }) => {
  if (payload.fields.preset !== statusSaid.fields.preset) unconfirmed.clear();
  statusSaid = payload;
  show();
});
invoke<{ state: FwState; status: FwStatus }>("fw_snapshot")
  .then((s) => {
    fwSaid = s.state;
    if (s.status.seq >= statusSaid.seq) statusSaid = s.status;
    show();
  })
  .catch(() => {});

/** A part of the state. Return a primitive or a part of the state itself, not a new object. */
export function useFw<T>(select: (s: FwState) => T): T {
  return useSyncExternalStore(subscribe, () => select(fw));
}

/** The latest status line's fields (key → text). */
export function useFwStatus(): Record<string, string> {
  return useSyncExternalStore(subscribe, () => status.fields);
}

/** v62: a primitive from the status line's fields: re-renders only when it changes (not on every line). */
export function useFwField<T extends string | number | null>(select: (f: Record<string, string>) => T): T {
  return useSyncExternalStore(subscribe, () => select(status.fields));
}

/** The last job that puts something in the storage: done again once there is room (fwManage.ts). */
let lastInstall: FwJob | null = null;
export const lastInstallJob = () => lastInstall;
const INSTALLS: FwJob["type"][] = ["import", "bulkImport", "presetImport", "makeLight", "makeLightAll", "fxInstall", "shellInstall", "shellAdd"];

export function fwJob(job: FwJob) {
  if (INSTALLS.includes(job.type)) lastInstall = job;
  // (these bring values of their own)
  if (job.type === "loadPreset" || job.type === "scene" || job.type === "newPreset" || job.type === "console") unconfirmed.clear();
  invoke("fw_job", { job }).catch((e) => console.error("fw_job", job, e));
}

export function fwCancel() {
  invoke("fw_cancel").catch((e) => console.error("fw_cancel", e));
}

const sentAt = new Map<string, number>();

/** Set a parameter or setting, sent so the pedal reads exactly the single-precision value. */
export function fwSet(key: string, value: number) {
  sentAt.set(key, Date.now());
  hold(key, value);
  fwJob({ type: "set", key, value: encode(value) });
}

/** Firmware #98: Amp `amp`'s Normalize: a value in dB (kept by its model, not the preset), or learn / stop. */
export function fwNormalize(amp: 1 | 2, action: number | "learn" | "stop") {
  if (typeof action === "number") sentAt.set(`nz${amp}`, Date.now());
  fwJob({ type: "normalize", amp, action: typeof action === "number" ? encode(action) : action });
}

/** Firmware #98: each Amp's Normalize from the status line (`nz=<Amp 1>,<Amp 2>`), and which Amp is learning and how
 * far along (`nz_learn=<Amp>:<percent>` or `-`). Null before build 163. */
export function normalizeOf(fields: Record<string, string>, amp: 1 | 2): { value: number | null; learning: number | null } | null {
  const nz = fields.nz;
  if (nz == null) return null;
  const v = parseFloat(nz.split(",")[amp - 1] ?? "");
  const [who, pct] = (fields.nz_learn ?? "-").split(":");
  return { value: Number.isFinite(v) ? v : null, learning: Number(who) === amp && pct != null ? Number(pct) : null };
}

/** Was this key changed here in the last moment? (Its new value then isn't a change made on the pedal.) */
export function sentRecently(key: string) {
  return Date.now() - (sentAt.get(key) ?? 0) < 1500;
}

/** A number from the status line (or null if absent or not a number). */
export function num(fields: Record<string, string>, key: string): number | null {
  const t = fields[key];
  if (t == null) return null;
  const v = parseFloat(t);
  return Number.isFinite(v) ? v : null;
}

/** Is the preset's chain free (v58, `chain_free=`)? Before v58 it is always fixed. */
export function isFreeChain(fields: Record<string, string>): boolean {
  return (num(fields, "chain_free") ?? 0) > 0.5;
}

/**
 * The chain from the status line's pos_* keys (the pedal sorts by position, ties by instance). Fixed: the eight (v60e: and the Wah);
 * free (v58): the blocks and copies at a position of 0 or more (-1: not in the chain).
 */
export function chainOrder(fields: Record<string, string>): InstId[] {
  const free = isFreeChain(fields);
  return INSTANCES.map((id, i) => ({ id, i, pos: num(fields, `pos_${id}`) ?? (i < 8 ? i : -1) }))
    .filter((x) => (free || x.id === "wah" ? x.pos >= -0.5 : x.i < 8))   // (v60e: a fixed chain may hold the Wah)
    .sort((a, b) => a.pos - b.pos || a.i - b.i)
    .map((x) => x.id);
}

/**
 * Build 83: each block's row in the Split (`row_<block>`: 1 A, 2 B; 0 the main chain). Only while the chain holds the
 * Split (the pedal clears the rows without it; over Bluetooth a stale value may linger, so it is ignored then).
 */
export function chainRows(fields: Record<string, string>, order: InstId[]): Partial<Record<InstId, 0 | 1 | 2>> {
  const out: Partial<Record<InstId, 0 | 1 | 2>> = {};
  if (!order.includes("split")) return out;
  for (const id of order) {
    const r = Math.round(num(fields, `row_${id}`) ?? 0);
    if (id !== "split" && (r === 1 || r === 2)) out[id] = r;
  }
  return out;
}

/* ---- UI-only state: the page shown and the block selected ---- */

export type FwTab = "sound" | "models" | "modules" | "shells" | "settings" | "screen" | "status";
export type FwDialog = { kind: "save"; preset: number; name: string } | { kind: "rename"; preset: number; name: string } | { kind: "new"; preset: number };
interface FwUi {
  tab: FwTab;
  block: InstId;
  /** The Settings group shown. */
  group: number;
  dialog: FwDialog | null;
  /** The Sound page's Save is scrolled out of view: a slim bar at the top shows it instead. */
  headerHidden: boolean;
  /** The Mixer popup is open. */
  mixer: boolean;
  /** The Drums popup is open. */
  drums: boolean;
  /** The Looper popup is open. */
  looper: boolean;
  /** The DSP and Resources popup is open. */
  dsp: boolean;
  /** The Storage popup is open. */
  stored: boolean;
  /** Pedal Settings › Storage: which of its views is open (null: the first). */
  storage: "manage" | "overview" | "stored" | "map" | "firmware" | null;
  /** The page Status & Backup was opened from (its Back goes there). */
  back: FwTab;
}
let ui: FwUi = { tab: "sound", block: "amp", group: 0, dialog: null, headerHidden: false, mixer: false, drums: false, looper: false, dsp: false, stored: false, storage: null, back: "sound" };
const uiListeners = new Set<() => void>();

export function useFwUi<T>(select: (s: FwUi) => T): T {
  return useSyncExternalStore(
    (l) => {
      uiListeners.add(l);
      return () => uiListeners.delete(l);
    },
    () => select(ui),
  );
}

export const getFwUi = () => ui;

export function setFwUi(patch: Partial<FwUi>) {
  ui = { ...ui, ...patch };
  uiListeners.forEach((l) => l());
}

if (import.meta.hot) import.meta.hot.accept(() => location.reload());
