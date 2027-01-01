// Preset exports (custom firmware): a preset with the NAM model and IR it uses (.ospreset), or all of them
// (.ospresets), and importing one onto any Open Stomp pedal (fw_presets.rs). Exports and imports are fw jobs; the
// import's preview comes from fw_preset_plan. This keeps the open import dialog.

import { invoke } from "@tauri-apps/api/core";
import { join } from "@tauri-apps/api/path";
import { open, save } from "@tauri-apps/plugin-dialog";
import { useSyncExternalStore } from "react";
import { fwJob } from "./fw";

export type ImportMode = { type: "empty" } | { type: "same" } | { type: "at"; preset: number };

export interface PlanSlot {
  kind: "nam" | "ir";
  name: string;
  file: string;
  /** An identical model is already in `slot`; otherwise it goes into the empty `slot` (1-based). */
  reuse: boolean;
  slot: number;
}

export interface PlanPreset {
  name: string;
  from: number | null;
  /** 1-based; 0: nowhere (see the plan's problem). */
  to: number;
  replaces: string | null;
  nam: number | null;
  ir: number | null;
  /** Firmware build 139: the second Amp's model and the second Cab's IR (older Managers' plans: absent). */
  nam2?: number | null;
  ir2?: number | null;
  notes: string[];
}

export interface ImportPlan {
  file: string;
  single: boolean;
  mode: ImportMode;
  presets: PlanPreset[];
  slots: PlanSlot[];
  problem: string | null;
  /** ... because its models and IRs don't fit: the bytes they take. */
  short?: number | null;
}

interface ImportState {
  path: string | null;
  mode: ImportMode;
  plan: ImportPlan | null;
  loading: boolean;
  error: string | null;
  confirm: boolean;
}

const CLOSED: ImportState = { path: null, mode: { type: "empty" }, plan: null, loading: false, error: null, confirm: false };
let state: ImportState = CLOSED;
const listeners = new Set<() => void>();
const set = (patch: Partial<ImportState>) => {
  state = { ...state, ...patch };
  listeners.forEach((l) => l());
};

export function useImport<T>(select: (s: ImportState) => T): T {
  return useSyncExternalStore(
    (l) => {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    () => select(state),
  );
}

/** A file name from a preset name. */
const fileName = (name: string) => name.replace(/[\\/:*?"<>|]+/g, "-").trim() || "preset";

async function exportPath(base: string, ext: string, title: string) {
  let defaultPath: string | undefined;
  try {
    defaultPath = await join(await invoke<string>("fw_presets_dir"), `${fileName(base)}.${ext}`);
  } catch {
    defaultPath = `${fileName(base)}.${ext}`;
  }
  return save({ title, defaultPath, filters: [{ name: "Open Stomp presets", extensions: [ext] }] });
}

/** Export preset `preset` (0-based) with its NAM model and IR. */
export async function exportPreset(preset: number, name: string) {
  const path = await exportPath(name, "ospreset", "Export Preset");
  if (path) fwJob({ type: "presetExport", preset, path });
}

export async function exportAllPresets() {
  const path = await exportPath(`Open Stomp presets ${new Date().toISOString().slice(0, 10)}`, "ospresets", "Export All Presets");
  if (path) fwJob({ type: "presetExportAll", path });
}

async function replan(path: string, mode: ImportMode) {
  set({ loading: true, error: null, confirm: false });
  try {
    const plan = await invoke<ImportPlan>("fw_preset_plan", { path, mode });
    if (state.path !== path) return;
    // one preset: offer the number it would go to into empties as the chosen number
    if (plan.single && mode.type === "empty" && plan.presets[0]?.to) {
      set({ plan, mode: { type: "at", preset: plan.presets[0].to - 1 }, loading: false });
    } else {
      set({ plan, mode, loading: false });
    }
  } catch (e) {
    if (state.path === path) set({ plan: null, loading: false, error: String(e) });
  }
}

/** Choose an export file and preview its import. */
export async function chooseImport() {
  const path = await open({ title: "Import Presets", multiple: false, directory: false, filters: [{ name: "Open Stomp presets", extensions: ["ospreset", "ospresets"] }] });
  if (typeof path !== "string") return;
  set({ ...CLOSED, path });
  await replan(path, { type: "empty" });
}

/** The same file again (after making room for it). */
export function reopenImport(path: string, mode: ImportMode) {
  set({ ...CLOSED, path });
  void replan(path, mode);
}

export function setImportMode(mode: ImportMode) {
  if (state.path) void replan(state.path, mode);
}

export const setImportConfirm = (confirm: boolean) => set({ confirm });
export const closeImport = () => set(CLOSED);

export function runImport() {
  const { path, mode, confirm, plan } = state;
  if (!path || !plan || plan.problem) return;
  fwJob({ type: "presetImport", path, mode, confirm });
  set(CLOSED);
}
