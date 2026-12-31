// Disconnect: the Manager lets go of the pedal, so another program can use it, and doesn't look for it until Connect
// (or the next start).

import { invoke } from "@tauri-apps/api/core";
import { useSyncExternalStore } from "react";

let releasing = false;
let since = 0;
const listeners = new Set<() => void>();
function set(on: boolean) {
  releasing = on;
  if (!on) since = Date.now();
  listeners.forEach((l) => l());
}

/** Disconnect was pressed (the pedal is let go of once the job running now, an import or a save, is done). */
export const useReleasing = () =>
  useSyncExternalStore(
    (l) => (listeners.add(l), () => void listeners.delete(l)),
    () => releasing,
  );

/** Connect was pressed in the last few seconds: a pedal known already comes back by itself. */
export const reconnecting = () => Date.now() - since < 1000;

export function release() {
  set(true);
  invoke("set_released", { on: true }).catch((e) => (set(false), console.error("set_released", e)));
}

export function reconnect() {
  set(false);
  invoke("set_released", { on: false }).catch((e) => console.error("set_released", e));
}
