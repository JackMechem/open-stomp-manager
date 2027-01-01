// Pedal data backups (custom firmware build 66 on): the pedal's NAM / IR slots, presets, settings, installed effects and shells, read into an
// .osdata file in Documents/Open Stomp/Data and put back (build 67) after a trip to the stock firmware. Making and
// restoring one are fw jobs (fw.rs `dataBackup`, `dataRestore`); this keeps the list of files (fw_data.rs).

import { invoke } from "@tauri-apps/api/core";
import { useSyncExternalStore } from "react";

export interface DataMeta {
  format: number;
  created: string;
  /** The `version` reply: "0.9.0 build 67 model=2". */
  firmware: string | null;
  build: number | null;
  modelId: number | null;
  model: string | null;
  /** [name, crc32 hex] of the boot program and unit config: which pedal it was read from. */
  unit: [string, string][];
  regions: { offset: number; length: number; sha256: string; crc32: string }[];
  /** [number from 1, name] of each used preset and slot. */
  summary: { presets: [number, string][]; nam: [number, string][]; ir: [number, string][]; effects: string[]; shells: string[] };
  app: string;
}

export interface DataInfo {
  id: string;
  file: string;
  path: string;
  valid: boolean;
  problem: string | null;
  meta: DataMeta | null;
}

export interface DataCheck {
  meta: DataMeta;
  file: string;
  /** Read from this pedal; null: the pedal can't tell. */
  sameUnit: boolean | null;
  sameModel: boolean | null;
  /** Why it can't be put back now, or null. */
  blocked: string | null;
  /** What happens to the installed effects and shells, when that needs saying. */
  note: string | null;
  /** The pedal's firmware is older than the backup's way of storing things: what goes back once it's laid out the older way. */
  converted: Converted | null;
}

export interface Converted {
  nam: number;
  ir: number;
  filters: number;
  effects: number;
  shells: number;
  leftOut: { what: string; name: string; why: string }[];
}

/** Which way a build stores things. A higher one finds everything a lower one stored, not the other way round: fixed places for each,
 * one storage for effects and shells (194), for the slots too (195), without the old places' edges (196). */
export const storageWay = (build: number | null) => (build == null || build < 194 ? 0 : Math.min(build - 193, 3));

/** From the `version` reply ("0.9.0 build 67 model=2"). */
export function buildOf(version: string | null): number | null {
  const m = version?.match(/build (\d+)/);
  return m ? Number(m[1]) : null;
}

export const firmwareText = (v: string | null) => v?.replace(/ model=\d+$/, "") ?? "unknown firmware";

/** Installed effects and shells are in it (backups made from build 77 on, by this Manager on). */
export const holdsEffects = (m: DataMeta) => m.regions.length > 2;

export function counts(m: DataMeta) {
  const s = m.summary;
  const n = (k: number, one: string, many: string) => `${k} ${k === 1 ? one : many}`;
  const own = holdsEffects(m) ? ` · ${n(s.effects.length, "effect", "effects")} · ${n(s.shells.length, "shell", "shells")}` : "";
  return `${n(s.presets.length, "preset", "presets")} · ${n(s.nam.length, "NAM model", "NAM models")} · ${n(s.ir.length, "IR", "IRs")}${own}`;
}

interface DataState {
  list: DataInfo[];
  /** The ids of the backups read from the pedal connected now (null: not known). */
  mine: string[] | null;
  loaded: boolean;
  error: string | null;
}

let state: DataState = { list: [], mine: null, loaded: false, error: null };
const listeners = new Set<() => void>();
const set = (patch: Partial<DataState>) => {
  state = { ...state, ...patch };
  listeners.forEach((l) => l());
};
const subscribe = (l: () => void) => {
  listeners.add(l);
  return () => listeners.delete(l);
};

export function useData<T>(select: (s: DataState) => T): T {
  return useSyncExternalStore(subscribe, () => select(state));
}

/** Read the Data folder again; with `pedal`, also ask the pedal (Open Stomp build 66) which backups are its own. */
export async function refreshData(pedal: boolean) {
  try {
    const list = await invoke<DataInfo[]>("fw_data_list");
    set({ list, loaded: true, error: null });
  } catch (e) {
    set({ loaded: true, error: String(e) });
  }
  if (!pedal) return set({ mine: null });
  try {
    set({ mine: await invoke<string[]>("fw_data_this_pedal") });
  } catch {
    set({ mine: null });
  }
}

export const openDataFolder = () => invoke("fw_data_open_folder").catch((e) => set({ error: String(e) }));
export const revealData = (id: string) => invoke("fw_data_reveal", { id }).catch((e) => set({ error: String(e) }));
/** `build`: as if the pedal ran that one (null: the pedal connected now). */
export const checkData = (path: string, build: number | null = null) => invoke<DataCheck>("fw_data_check", { path, build });
