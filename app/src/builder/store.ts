// Effect Builder: the effect being drawn, its undo steps, and the effects kept on this computer (in the browser's or the
// app's storage, as they are drawn). Whether the page is open is here too.
import { useSyncExternalStore } from "react";
import { emptyEffect, readEffect, type Effect } from "./effect";

interface State {
  open: boolean;
  effect: Effect;
  past: Effect[];
  future: Effect[];
  /** Selected boxes, or one wire (`to.in`). */
  boxes: ReadonlySet<string>;
  wire: string | null;
  /** Storage refused the last save. */
  unsaved: boolean;
}
export interface Saved {
  id: string;
  name: string;
  time: number;
}

const KEY = "open-stomp.builder.", LAST = `${KEY}last`, LIST = `${KEY}list`;
const read = (k: string) => {
  try {
    return localStorage.getItem(k);
  } catch {
    return null;
  }
};
const NONE: ReadonlySet<string> = new Set();
function first(): Effect {
  try {
    const last = read(LAST), text = last && read(KEY + last);
    if (text) return readEffect(text);
  } catch {
    // (damaged: a new one)
  }
  return emptyEffect();
}
let state: State = { open: false, effect: first(), past: [], future: [], boxes: NONE, wire: null, unsaved: false };
const listeners = new Set<() => void>();
function set(p: Partial<State>) {
  state = { ...state, ...p };
  listeners.forEach((l) => l());
}
export const useBuilder = <T,>(f: (s: State) => T): T =>
  useSyncExternalStore(
    (l) => {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    () => f(state),
  );
export const getBuilder = () => state;
export const openBuilder = () => set({ open: true });
export const closeBuilder = () => set({ open: false });

export function savedEffects(): Saved[] {
  try {
    const l = JSON.parse(read(LIST) ?? "[]");
    return Array.isArray(l) ? l.filter((x) => x && typeof x.id === "string").sort((a, b) => b.time - a.time) : [];
  } catch {
    return [];
  }
}
let timer = 0;
/** Kept as it is drawn, half a second after the last change. */
function keep() {
  clearTimeout(timer);
  timer = window.setTimeout(keepNow, 500);
}
export function keepNow() {
  clearTimeout(timer);
  const e = state.effect;
  try {
    localStorage.setItem(KEY + e.id, JSON.stringify(e));
    localStorage.setItem(LIST, JSON.stringify([{ id: e.id, name: e.name, time: Date.now() }, ...savedEffects().filter((x) => x.id !== e.id)]));
    localStorage.setItem(LAST, e.id);
    if (state.unsaved) set({ unsaved: false });
  } catch {
    if (!state.unsaved) set({ unsaved: true });
  }
}
window.addEventListener("pagehide", () => state.past.length > 0 && keepNow());
export function forget(id: string) {
  try {
    localStorage.removeItem(KEY + id);
    localStorage.setItem(LIST, JSON.stringify(savedEffects().filter((x) => x.id !== id)));
  } catch {
    // (it stays in the list)
  }
}
export function openSaved(id: string) {
  const text = read(KEY + id);
  if (text) openEffect(readEffect(text));
}
/** Another effect to draw on (the one before it is kept). */
export function openEffect(effect: Effect) {
  if (state.past.length) keepNow();
  set({ effect, past: [], future: [], boxes: NONE, wire: null });
}

let lastTag = "", lastAt = 0;
/** One change. Changes with the same `tag` shortly after each other (a slider being moved) are one undo step. */
export function edit(f: (e: Effect) => Effect, tag = "") {
  const next = f(state.effect);
  if (next === state.effect) return;
  const now = Date.now(), same = tag !== "" && tag === lastTag && now - lastAt < 1000;
  lastTag = tag;
  lastAt = now;
  set({ effect: next, past: same ? state.past : [...state.past.slice(-199), state.effect], future: [] });
  keep();
}
export function undo() {
  const e = state.past[state.past.length - 1];
  if (!e) return;
  lastTag = "";
  set({ effect: e, past: state.past.slice(0, -1), future: [state.effect, ...state.future], wire: null });
  keep();
}
export function redo() {
  const [e, ...rest] = state.future;
  if (!e) return;
  lastTag = "";
  set({ effect: e, past: [...state.past, state.effect], future: rest, wire: null });
  keep();
}
export const select = (boxes: Iterable<string>, wire: string | null = null) => set({ boxes: new Set(boxes), wire });

if (import.meta.hot) import.meta.hot.accept(() => location.reload());
