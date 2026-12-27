// UI-only state: which dialog and tool popup are open and whether the activity log shows. Pedal state lives
// in store.ts, preferences in prefs.ts.

import { useSyncExternalStore } from "react";
import type { SlotKind } from "./types";

export type Dialog =
  | { kind: "save"; slot: number; name: string }
  /** `back`: the dialog to return to when this one closes (the Models popup). */
  | { kind: "rename"; slotKind: SlotKind; slot: number; name: string; back?: Dialog }
  | { kind: "import"; slotKind: SlotKind; slot: number | null; back?: Dialog }
  | { kind: "export"; preset: number | null }
  /** `path`: a preset file to open straight away. */
  | { kind: "restore"; path?: string }
  | { kind: "replay" }
  /** Move a preset to another slot; `to` is preselected. */
  | { kind: "move"; from: number; to: number }
  | { kind: "settings"; section: SettingsSection }
  /** The user amp (NAM) and cab (IR) slots. */
  | { kind: "models" };

export type SettingsSection = "appearance" | "pedal" | "audio" | "help" | "advanced" | "about";

/** The pedal's tools, each shown in a popup (Tools.tsx). */
export type Tool = "tuner" | "looper" | "drums";

interface UiState {
  dialog: Dialog | null;
  /** The tool popup, shown over any dialog. */
  tool: Tool | null;
  showLog: boolean;
  /** On a phone the preset list is a drawer (styles/phone.css): whether it is out. */
  presetsOut: boolean;
}

const LOG_KEY = "open-stomp.showLog";

function storedShowLog() {
  try {
    return localStorage.getItem(LOG_KEY) === "1";
  } catch {
    return false;
  }
}

let state: UiState = { dialog: null, tool: null, showLog: storedShowLog(), presetsOut: false };
const listeners = new Set<() => void>();

function set(patch: Partial<UiState>) {
  state = { ...state, ...patch };
  listeners.forEach((l) => l());
}

export function useUi<T>(select: (s: UiState) => T): T {
  return useSyncExternalStore(
    (l) => {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    () => select(state),
  );
}

export const openDialog = (dialog: Dialog) => set({ dialog });
// for tools/dev/webdriver.py, which can't drive native file dialogs
if (import.meta.env.DEV) Object.assign(window, { __openDialog: openDialog });
/** Close the dialog, going back to the one it was opened from, if any. */
export const closeDialog = () => {
  const d = state.dialog;
  set({ dialog: d && "back" in d && d.back ? d.back : null });
};
export const openSettings = (section: SettingsSection = "appearance") => set({ dialog: { kind: "settings", section } });
export const openTool = (tool: Tool) => set({ tool });
/** A small screen: the same condition as styles/phone.css. */
export const isPhone = () => window.matchMedia("(max-width: 700px), (max-width: 950px) and (max-height: 500px)").matches;
export const setPresetsOut = (presetsOut: boolean) => set({ presetsOut });
/** Close the popup if it shows `tool`. */
export const closeTool = (tool: Tool) => state.tool === tool && set({ tool: null });

export function setShowLog(showLog: boolean) {
  set({ showLog });
  try {
    localStorage.setItem(LOG_KEY, showLog ? "1" : "0");
  } catch {
    // private window or blocked storage: the choice just isn't remembered
  }
}

// Editing this file during development reloads the window: a hot update would leave some components
// holding the old copy of this state and others the new one.
if (import.meta.hot) import.meta.hot.accept(() => location.reload());
