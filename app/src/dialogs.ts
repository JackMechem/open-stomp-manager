// Questions and notices in the app's own dialogs. (The dialog plugin replaces window.confirm with an async one that
// returns a Promise, which a plain `if (window.confirm(...))` takes as yes: never use window.confirm / window.alert.)
import { confirm, message } from "@tauri-apps/plugin-dialog";

const TITLE = "Open Stomp Manager";

/** Ask before doing something: true when the person chose `yes`. */
export function ask(text: string, yes = "OK"): Promise<boolean> {
  return confirm(text, { title: TITLE, kind: "warning", okLabel: yes, cancelLabel: "Cancel" }).catch(() => false);
}

/** Tell the person something (no choice to make). */
export function tell(text: string): Promise<void> {
  return message(text, { title: TITLE }).then(() => undefined, () => undefined);
}
