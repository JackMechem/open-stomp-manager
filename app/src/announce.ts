// What a screen reader is told (issues #91, #93): short messages, spoken from one live region that is always on the page
// (components/Announcer.tsx). A message shown on screen is not announced by itself: give it to `announce`, or to
// `useAnnounce` where it is drawn. Never a timer or a counter: it would talk without a pause.
import { useEffect, useRef } from "react";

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

// Editing this file during development reloads the window (as store.ts)
if (import.meta.hot) import.meta.hot.accept(() => location.reload());
