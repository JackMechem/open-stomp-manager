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
  /** The side panel (SidePanel.tsx): collapsed, then shown over the page for now, and its width (null: the usual one). */
  sideCollapsed: boolean;
  /** The layout before the side panel had the pages: they and the tools in the top bar, each page's lists on the page. */
  legacyLayout: boolean;
  sidePeek: boolean;
  sideWidth: number | null;
  /** Where a page puts its own part of the panel (SideContent.tsx), and whether one has (else: the presets). */
  sideSlot: HTMLElement | null;
  sideFilled: boolean;
}

const LOG_KEY = "open-stomp.showLog";
const SIDE_KEY = "open-stomp.sideCollapsed";
/** "side": the side panel has the pages. Anything else: the legacy layout, so nobody's changes unasked. */
const LAYOUT_KEY = "open-stomp.layout";
const WIDTH_KEY = "open-stomp.sideWidth";
export const SIDE_MIN = 208;
/** With the pages' strip of icons (a pedal on Open Stomp); styles/layout.css has it too. */
export const SIDE_MIN_FW = 260;
export const SIDE_MAX = 440;

function stored(key: string) {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

function store(key: string, value: string | null) {
  try {
    if (value == null) localStorage.removeItem(key);
    else localStorage.setItem(key, value);
  } catch {
    // private window or blocked storage: the choice just isn't remembered
  }
}

const sideClamp = (w: number, min = SIDE_MIN) => Math.round(Math.min(SIDE_MAX, Math.max(min, w)));
const storedWidth = Number(stored(WIDTH_KEY));

let state: UiState = { dialog: null, tool: null, showLog: stored(LOG_KEY) === "1", presetsOut: false,
  legacyLayout: stored(LAYOUT_KEY) !== "side", sideCollapsed: stored(SIDE_KEY) === "1", sidePeek: false, sideWidth: storedWidth ? sideClamp(storedWidth) : null, sideSlot: null, sideFilled: false };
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
export const PHONE = "(max-width: 700px), (max-width: 950px) and (max-height: 500px)";
export const isPhone = () => window.matchMedia(PHONE).matches;
export const setPresetsOut = (presetsOut: boolean) => set({ presetsOut });
/** Close the popup if it shows `tool`. */
export const closeTool = (tool: Tool) => state.tool === tool && set({ tool: null });

export function setShowLog(showLog: boolean) {
  set({ showLog });
  store(LOG_KEY, showLog ? "1" : "0");
}

export function setSideCollapsed(sideCollapsed: boolean) {
  set({ sideCollapsed, sidePeek: false });
  store(SIDE_KEY, sideCollapsed ? "1" : null);
}

export function setLegacyLayout(legacyLayout: boolean) {
  set({ legacyLayout, sidePeek: false });
  store(LAYOUT_KEY, legacyLayout ? null : "side");
}

export const setSidePeek = (sidePeek: boolean) => state.sidePeek !== sidePeek && set({ sidePeek });

export const setSideSlot = (sideSlot: HTMLElement | null) => set({ sideSlot });
export const setSideFilled = (sideFilled: boolean) => set({ sideFilled });

export function setSideWidth(width: number | null, min?: number) {
  const sideWidth = width == null ? null : sideClamp(width, min);
  if (sideWidth === state.sideWidth) return;
  set({ sideWidth });
  store(WIDTH_KEY, sideWidth == null ? null : String(sideWidth));
}

// Editing this file during development reloads the window: a hot update would leave some components
// holding the old copy of this state and others the new one.
if (import.meta.hot) import.meta.hot.accept(() => location.reload());
