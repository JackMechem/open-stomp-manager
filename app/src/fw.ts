// Custom firmware (private): the Rust side (src-tauri/src/fw.rs) emits `fw` with its whole state.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useSyncExternalStore } from "react";

export type FwKind = "nam" | "ir";

export interface FwState {
  connected: boolean;
  port: string | null;
  amp: string | null;
  cab: string | null;
  dsp: number | null;
  namSlots: (string | null)[];
  irSlots: (string | null)[];
  busy: string | null;
  message: { text: string; error: boolean } | null;
}

const EMPTY: FwState = { connected: false, port: null, amp: null, cab: null, dsp: null, namSlots: [], irSlots: [], busy: null, message: null };
let fw: FwState = EMPTY;
const listeners = new Set<() => void>();
const set = (s: FwState) => {
  fw = s;
  listeners.forEach((l) => l());
};

listen<FwState>("fw", ({ payload }) => set(payload));
invoke<FwState>("fw_snapshot").then(set).catch(() => {});

export function useFw(): FwState {
  return useSyncExternalStore(
    (l) => {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    () => fw,
  );
}

/** Convert and upload a file; with a slot (0-based) also save it there. */
export function fwImport(kind: FwKind, slot: number | null, path: string, name?: string) {
  invoke("fw_import", { kind, slot, path, name: name ?? null }).catch((e) => console.error("fw_import", e));
}

export function fwDelete(kind: FwKind, slot: number) {
  invoke("fw_delete", { kind, slot }).catch((e) => console.error("fw_delete", e));
}

export function fwRefresh() {
  invoke("fw_refresh").catch((e) => console.error("fw_refresh", e));
}
