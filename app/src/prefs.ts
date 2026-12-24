// App preferences kept on this computer: the theme, the user's custom CSS file and their own CSS edited
// in Settings, and the update channel (kept by the app itself, update.rs, as its startup check needs it). Themes are sets of colour tokens in styles/global.css, picked with `data-theme` on <html>.
// The custom CSS file and then the edited CSS are added after every other style, so they can change any
// token or rule; the edited CSS comes last, so the colours picked in Settings always show.

import { invoke } from "@tauri-apps/api/core";
import { useSyncExternalStore } from "react";

export type ThemeId = "system" | "graphite" | "slate" | "midnight" | "valve" | "oxblood" | "haze" | "daylight" | "tweed" | "contrast";

export const THEMES: { id: ThemeId; name: string; description: string }[] = [
  { id: "system", name: "Match System", description: "Graphite or Daylight, following your computer" },
  { id: "graphite", name: "Graphite", description: "Neutral dark grey with a blue accent" },
  { id: "slate", name: "Slate", description: "Cool dark grey with a green light" },
  { id: "midnight", name: "Midnight", description: "Dark navy with a cyan accent" },
  { id: "valve", name: "Valve", description: "Warm dark grey with the amber of a valve amp's light" },
  { id: "oxblood", name: "Oxblood", description: "Deep red-brown with a gold accent" },
  { id: "haze", name: "Haze", description: "Dark purple with a pink accent" },
  { id: "daylight", name: "Daylight", description: "Light, for bright rooms, with a blue accent" },
  { id: "tweed", name: "Tweed", description: "Light and warm like a tweed amp, with a red accent" },
  { id: "contrast", name: "High Contrast", description: "Black and white with a yellow accent" },
];

interface Prefs {
  theme: ThemeId;
  /** The custom CSS file, if one is chosen. */
  cssPath: string | null;
  /** Why the custom CSS file couldn't be loaded. */
  cssError: string | null;
  /** CSS edited in Settings (the colour pickers write into it too). */
  cssText: string;
  /** Which Manager releases the updater follows (update.rs). */
  updateChannel: UpdateChannel;
  /** Which effects library list the Modules page reads (#79): the update channel's, or one of its own. */
  libraryChannel: LibraryChannel;
  /** The tuner popup says the note and how far off it is, for screen readers. */
  speakTuning: boolean;
}

export type UpdateChannel = "stable" | "beta";
export type LibraryChannel = "follow" | UpdateChannel;

const THEME_KEY = "open-stomp.theme";
const CSS_KEY = "open-stomp.customCss";
const TEXT_KEY = "open-stomp.customCssText";
const LIBRARY_KEY = "open-stomp.libraryChannel";
const TUNING_KEY = "open-stomp.speakTuning";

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

const initialTheme = stored(THEME_KEY) as ThemeId | null;
let state: Prefs = {
  theme: THEMES.some((t) => t.id === initialTheme) ? initialTheme! : "system",
  cssPath: stored(CSS_KEY),
  cssError: null,
  cssText: stored(TEXT_KEY) ?? "",
  updateChannel: "stable",
  libraryChannel: ((c) => (c === "stable" || c === "beta" ? c : "follow"))(stored(LIBRARY_KEY)),
  speakTuning: stored(TUNING_KEY) === "1",
};
const listeners = new Set<() => void>();

function set(patch: Partial<Prefs>) {
  state = { ...state, ...patch };
  listeners.forEach((l) => l());
}

export function usePrefs<T>(select: (s: Prefs) => T): T {
  return useSyncExternalStore(
    (l) => {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    () => select(state),
  );
}

const dark = window.matchMedia("(prefers-color-scheme: dark)");

function applyTheme() {
  const t = state.theme === "system" ? (dark.matches ? "graphite" : "daylight") : state.theme;
  document.documentElement.dataset.theme = t;
}

/** The effects library's channel (Modules page): Follow the Manager (its update channel), Stable or Beta. */
export function setLibraryChannel(libraryChannel: LibraryChannel) {
  set({ libraryChannel });
  store(LIBRARY_KEY, libraryChannel === "follow" ? null : libraryChannel);
}

export function setSpeakTuning(speakTuning: boolean) {
  set({ speakTuning });
  store(TUNING_KEY, speakTuning ? "1" : null);
}

export function setTheme(theme: ThemeId) {
  set({ theme });
  store(THEME_KEY, theme);
  applyTheme();
}

/** The custom CSS file's and the edited CSS's <style> elements, moved to the end of <head> in that order. */
function styleElements() {
  const get = (id: string) => {
    let el = document.getElementById(id) as HTMLStyleElement | null;
    if (!el) {
      el = document.createElement("style");
      el.id = id;
    }
    return el;
  };
  const file = get("custom-theme");
  const text = get("custom-css");
  // always last, so they win over the app's styles (Vite adds component styles as they load)
  document.head.append(file, text);
  return { file, text };
}

/** Read the custom CSS file again and apply it; the file can be edited while the app runs. */
export async function reloadCustomCss() {
  const path = state.cssPath;
  if (!path) {
    document.getElementById("custom-theme")?.remove();
    return;
  }
  try {
    const text = await invoke<string>("read_theme", { path });
    if (state.cssPath !== path) return;
    styleElements().file.textContent = text;
    if (state.cssError) set({ cssError: null });
  } catch (e) {
    if (state.cssPath === path) set({ cssError: String(e) });
  }
}

export function setCustomCss(path: string | null) {
  set({ cssPath: path, cssError: null });
  store(CSS_KEY, path);
  reloadCustomCss();
}

let saveTimer: ReturnType<typeof setTimeout> | undefined;

/** Replace the edited CSS; it applies straight away and is saved a moment later. */
export function setCssText(cssText: string) {
  set({ cssText });
  styleElements().text.textContent = cssText;
  clearTimeout(saveTimer);
  saveTimer = setTimeout(() => store(TEXT_KEY, cssText || null), 300);
}

const ROOT_BLOCK = /:root\s*\{([^}]*)\}/;
/** A declaration of variable `name` (letters, digits and dashes), with what comes before it kept in $1. */
const declaration = (name: string) => new RegExp(`(^|[;{\\s])${name}\\s*:\\s*([^;]*);`);

/** The value `css` gives a variable in its first `:root { }` block, if any. */
export function cssVar(css: string, name: string): string | null {
  const m = css.match(ROOT_BLOCK)?.[1].match(declaration(name));
  return m ? m[2].trim() : null;
}

/** `css` with a variable set in its first `:root { }` block (added when missing), or removed for null. */
export function withCssVar(css: string, name: string, value: string | null): string {
  const root = css.match(ROOT_BLOCK);
  if (!root) return value == null ? css : `:root {\n  ${name}: ${value};\n}\n${css ? `\n${css}` : ""}`;
  let body = root[1];
  const decl = declaration(name);
  if (decl.test(body)) {
    // removing also drops the line's indentation
    body = value == null ? body.replace(new RegExp(`\\n?[ \\t]*${name}\\s*:[^;]*;`), "") : body.replace(decl, `$1${name}: ${value};`);
  } else if (value != null) {
    body = `${body.replace(/\s*$/, "")}\n  ${name}: ${value};\n`;
  }
  const at = root.index!;
  return css.slice(0, at) + `:root {${body}}` + css.slice(at + root[0].length);
}

/** Choose the update channel; the app then looks for updates on it. */
export async function setUpdateChannel(updateChannel: UpdateChannel) {
  const was = state.updateChannel;
  set({ updateChannel });
  try {
    await invoke("set_update_channel", { channel: updateChannel });
  } catch {
    set({ updateChannel: was });
  }
}

/** Apply the saved theme and custom CSS, and keep them current. Call once at startup. */
export function startPrefs() {
  invoke<UpdateChannel>("update_channel")
    .then((updateChannel) => set({ updateChannel }))
    .catch(() => {});
  applyTheme();
  styleElements().text.textContent = state.cssText;
  dark.addEventListener("change", applyTheme);
  reloadCustomCss();
  // pick up edits made to the custom CSS file in another program
  window.addEventListener("focus", reloadCustomCss);
}

/** A starting point for a custom theme: every token, with the Graphite values. */
export const STARTER_THEME = `/* A custom theme for Open Stomp Manager.
 *
 * Change the values below, then load this file in Settings > Appearance > CSS File.
 * The app reads it again whenever its window comes to the front, so you can keep this file
 * open in an editor and switch back to the app to see each change.
 *
 * Everything here is ordinary CSS, applied after the app's own styles: you can also restyle
 * any part of the interface. Guide: https://open-stomp.dev/manager/themes
 */

:root {
  /* Backgrounds, from the window itself up to controls */
  --bg: #1c1d1f;          /* the window */
  --surface: #232427;     /* the preset list, panels and dialogs */
  --raised: #2c2d31;      /* buttons, fields and selected items */
  --hover: #34363a;       /* anything under the pointer */
  --line: #3a3c41;        /* borders and dividers */

  /* Text */
  --text: #ecedf0;        /* main text */
  --text-2: #a7aab2;      /* labels and secondary text */
  --text-3: #8b8e96;      /* hints and empty values */

  /* The accent: the logo, the selected preset, switches and main buttons */
  --accent: #4c8dff;
  --accent-text: #0b1526; /* text on top of the accent */

  /* Messages */
  --danger: #f07a6e;
  --success: #6fd49a;

  /* Each effect block, as the pedal lights it */
  --mod-gate: #7fd8c0;
  --mod-odfx: #ff9f43;    /* Drive/FX */
  --mod-amp: #ff5e5b;
  --mod-cab: #d6ae82;
  --mod-eq: #fed35a;
  --mod-mod: #4cd7f6;
  --mod-delay: #5b9cff;
  --mod-reverb: #a98bff;
  --mod-wah: #f0c83c;
  --mod-split: #96c8d2;
  --mod-loop: #ff6fb0;    /* the looper, in the activity log */
  --mod-drum: #3edb8a;    /* the drum machine, in the activity log */

  /* Shape and type */
  --radius: 10px;         /* panels and dialogs */
  --radius-sm: 6px;       /* buttons and fields */
  --font: "Archivo", system-ui, sans-serif;

  color-scheme: dark;     /* "light" for light themes: native menus and scrollbars follow */
}
`;

// Editing this file during development reloads the window: a hot update would leave some components
// holding the old copy of this state and others the new one.
if (import.meta.hot) import.meta.hot.accept(() => location.reload());
