// Custom firmware (private): the Rust side (src-tauri/src/fw.rs) emits `fw` with its state whenever it changes
// and `fw-status` with every status line (5 a second). Jobs go back through `fw_job`.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useSyncExternalStore } from "react";
import { BLOCKS, encode, type BlockId } from "./fwParams";

export type FwKind = "nam" | "ir";

export interface FwState {
  connected: boolean;
  port: string | null;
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
  usbNam: string | null;
  usbIr: string | null;
  perf: string | null;
  bench: string | null;
  console: { sent: boolean; text: string }[];
  busy: string | null;
  progress: [number, number] | null;
  cancellable: boolean;
  message: { text: string; error: boolean } | null;
  /** What a bulk import of these packs would do (previewPacks), until it runs or is closed. */
  packPreview: PackPreview | null;
}

export interface PackPreview {
  paths: string[];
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
  | { type: "bulkImport"; paths: string[] }
  | { type: "previewPacks"; paths: string[] }
  | { type: "closePreview" }
  | { type: "delete"; kind: FwKind; slot: number }
  | { type: "set"; key: string; value: string }
  | { type: "chain"; order: string[] }
  | { type: "loadPreset"; preset: number }
  | { type: "savePreset"; preset: number; name: string }
  | { type: "renamePreset"; preset: number; name: string }
  | { type: "deletePreset"; preset: number }
  | { type: "themeColor"; role: string; color: string }
  | { type: "themeCopy" }
  | { type: "ui"; action: string; count: number | null }
  | { type: "perf" }
  | { type: "bench"; steps: number }
  | { type: "console"; line: string }
  | { type: "clearMessage" };

const EMPTY: FwState = {
  connected: false,
  port: null,
  keys: [],
  namSlots: [],
  irSlots: [],
  presets: [],
  settings: {},
  unsaved: [],
  themes: [],
  themeColors: null,
  usbNam: null,
  usbIr: null,
  perf: null,
  bench: null,
  console: [],
  busy: null,
  progress: null,
  cancellable: false,
  message: null,
  packPreview: null,
};

let fw: FwState = EMPTY;
let status: FwStatus = { seq: 0, fields: {} };
const listeners = new Set<() => void>();
const notify = () => listeners.forEach((l) => l());
const subscribe = (l: () => void) => {
  listeners.add(l);
  return () => listeners.delete(l);
};

listen<FwState>("fw", ({ payload }) => {
  fw = payload;
  notify();
});
listen<FwStatus>("fw-status", ({ payload }) => {
  status = payload;
  notify();
});
invoke<{ state: FwState; status: FwStatus }>("fw_snapshot")
  .then((s) => {
    fw = s.state;
    if (s.status.seq >= status.seq) status = s.status;
    notify();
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

export function fwJob(job: FwJob) {
  invoke("fw_job", { job }).catch((e) => console.error("fw_job", job, e));
}

export function fwCancel() {
  invoke("fw_cancel").catch((e) => console.error("fw_cancel", e));
}

const sentAt = new Map<string, number>();

/** Set a parameter or setting, sent so the pedal reads exactly the single-precision value. */
export function fwSet(key: string, value: number) {
  sentAt.set(key, Date.now());
  fwJob({ type: "set", key, value: encode(value) });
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

/** The chain order from the status line's pos_* keys (the pedal sorts by position, ties by block id). */
export function chainOrder(fields: Record<string, string>): BlockId[] {
  return BLOCKS.map((b, i) => ({ id: b.id, i, pos: num(fields, `pos_${b.id}`) ?? i }))
    .sort((a, b) => a.pos - b.pos || a.i - b.i)
    .map((x) => x.id);
}

/* ---- UI-only state: the page shown and the block selected ---- */

export type FwTab = "sound" | "models" | "settings" | "status";
export type FwDialog = { kind: "save"; preset: number; name: string } | { kind: "rename"; preset: number; name: string };
interface FwUi {
  tab: FwTab;
  block: BlockId;
  /** The Settings group shown. */
  group: number;
  dialog: FwDialog | null;
}
let ui: FwUi = { tab: "sound", block: "amp", group: 0, dialog: null };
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

export function setFwUi(patch: Partial<FwUi>) {
  ui = { ...ui, ...patch };
  uiListeners.forEach((l) => l());
}

if (import.meta.hot) import.meta.hot.accept(() => location.reload());
