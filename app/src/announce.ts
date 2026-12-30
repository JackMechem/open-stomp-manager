// What a screen reader is told (issues #91, #93): short messages, spoken from one live region that is always on the page
// (components/Announcer.tsx). A message shown on screen is not announced by itself: give it to `announce`, or to
// `useAnnounce` where it is drawn. Never a timer or a counter: it would talk without a pause.
import { useEffect, useRef, useState } from "react";

export interface Announcement {
  id: number;
  text: string;
  /** An error: spoken at once, over what is being read. */
  alert: boolean;
}

/** How long a message stays in the region: long enough to be picked up, not found again later when reading the page. */
const KEEP_MS = 6000;

let next = 1;
let said: Announcement[] = [];
const listeners = new Set<() => void>();

export const announcements = () => said;
export function subscribeAnnouncements(l: () => void) {
  listeners.add(l);
  return () => {
    listeners.delete(l);
  };
}

function set(list: Announcement[]) {
  said = list;
  listeners.forEach((l) => l());
}

/** Say `text`. Each message is a new element, so the same words twice are said twice. */
export function announce(text: string, alert = false) {
  const t = text.trim();
  if (!t) return;
  const id = next++;
  set([...said, { id, text: t, alert }]);
  setTimeout(() => set(said.filter((a) => a.id !== id)), KEEP_MS);
}

/** Say `text` when it appears and whenever it changes (null: nothing). */
export function useAnnounce(text: string | null | undefined, alert = false) {
  const last = useRef<string | null>(null);
  useEffect(() => {
    const was = last.current;
    last.current = text ?? null;
    if (text && text !== was) announce(text, alert);
  }, [text, alert]);
}

/** Say `text` when it changes, not when it first appears (a state that is already on screen when a popup opens). */
export function useAnnounceChange(text: string | null | undefined) {
  const last = useRef(text);
  useEffect(() => {
    const was = last.current;
    last.current = text;
    if (was != null && text && text !== was) announce(text);
  }, [text]);
}

/** A control's name that follows the pedal's readings (a load in %): kept as it was while the control has the focus, or a screen
 * reader would say each change. */
export function useSteadyName(name: string) {
  const [kept, setKept] = useState<string | null>(null);
  return { "aria-label": kept ?? name, onFocus: () => setKept(name), onBlur: () => setKept(null) };
}

/** How many a search found, once the typing pauses. */
export function useAnnounceFound(query: string, found: number, one: string, many = `${one}s`) {
  const text = !query.trim() ? null : found === 0 ? `No ${one} found` : `${found} ${found === 1 ? one : many} found`;
  useEffect(() => {
    if (!text) return;
    const t = setTimeout(() => announce(text), 600);
    return () => clearTimeout(t);
  }, [text]);
}

/** How long the pedal has to confirm a save before it's no longer waited for. */
const SAVE_MS = 10000;
let saving: { slot: number; until: number } | null = null;
/** A preset was sent to be saved (stock firmware): said once the pedal has it (Announcer). */
export const savingPreset = (slot: number) => {
  saving = { slot, until: Date.now() + SAVE_MS };
};
/** Is `slot` being saved? Asking with `done` ends the wait. */
export function isSaving(slot: number, done = false) {
  const yes = saving != null && saving.slot === slot && Date.now() < saving.until;
  if (yes && done) saving = null;
  return yes;
}

// Editing this file during development reloads the window (as store.ts)
if (import.meta.hot) import.meta.hot.accept(() => location.reload());
