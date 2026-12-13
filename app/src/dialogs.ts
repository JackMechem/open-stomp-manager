// Questions and notices, in the app's own dialog (ConfirmHost, components/Confirm.tsx), not the system's: they look
// like the rest of the app, and a question asked often can be turned off ("Don't ask again", remembered on this
// computer; Settings › Advanced asks them all again). Never window.confirm / window.alert: the dialog plugin makes them
// async, and a plain `if (window.confirm(...))` takes the Promise as yes.
import { useSyncExternalStore } from "react";

export interface Question {
  /** Short, as a heading: "Delete Preset?" */
  title: string;
  text: string;
  /** The button that goes ahead: says what it does ("Delete"), never "OK". */
  yes: string;
  /** Red: it removes or resets something. */
  danger?: boolean;
  /** Remembered when "Don't ask again" is ticked; no key, no box (a notice, or a question that must always be asked). */
  key?: string;
  /** A notice: only an OK button. */
  notice?: boolean;
}

interface Pending extends Question {
  resolve: (yes: boolean) => void;
}

const SKIP_KEY = "open-stomp.skipQuestions";

function readSkipped(): string[] {
  try {
    const v = JSON.parse(localStorage.getItem(SKIP_KEY) ?? "[]");
    return Array.isArray(v) ? v.filter((k) => typeof k === "string") : [];
  } catch {
    return [];
  }
}

let skipped = readSkipped();
let queue: Pending[] = [];
const listeners = new Set<() => void>();
const changed = () => listeners.forEach((l) => l());

function subscribe(l: () => void) {
  listeners.add(l);
  return () => listeners.delete(l);
}

/** The question on screen now (the first of any waiting). */
export const useQuestion = () => useSyncExternalStore(subscribe, () => queue[0] ?? null);
/** How many questions are turned off. */
export const useSkippedCount = () => useSyncExternalStore(subscribe, () => skipped.length);

/** Ask before doing something: true when the person chose `yes` (straight away when they said not to ask again). */
export function ask(q: Question): Promise<boolean> {
  if (q.key && skipped.includes(q.key)) return Promise.resolve(true);
  return new Promise((resolve) => {
    queue = [...queue, { ...q, resolve }];
    changed();
  });
}

/** Tell the person something (no choice to make). */
export function tell(title: string, text: string): Promise<void> {
  return ask({ title, text, yes: "OK", notice: true }).then(() => undefined);
}

/** The question on screen is answered (dontAsk: and not to ask it again). */
export function answer(yes: boolean, dontAsk = false) {
  const [q, ...rest] = queue;
  if (!q) return;
  queue = rest;
  if (yes && dontAsk && q.key && !skipped.includes(q.key)) {
    skipped = [...skipped, q.key];
    try {
      localStorage.setItem(SKIP_KEY, JSON.stringify(skipped));
    } catch {
      // private window or blocked storage: asked again next time
    }
  }
  changed();
  q.resolve(yes);
}

/** Every question is asked again. */
export function askAllAgain() {
  skipped = [];
  try {
    localStorage.removeItem(SKIP_KEY);
  } catch {
    // (nothing stored)
  }
  changed();
}
