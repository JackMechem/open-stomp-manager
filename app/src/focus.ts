// Where the keyboard focus goes when the control that had it is gone: a screen reader or keyboard user must never be
// left at the top of the window.
import { useCallback, useEffect, useRef, useState } from "react";

export const focusLost = () => document.activeElement == null || document.activeElement === document.body;

/** Focus the heading of the page shown (not in the preset list or a dialog). */
export function focusPage() {
  const heading = document.querySelector<HTMLElement>(".main .fw-group-body h3") ?? document.querySelector<HTMLElement>(".main h1, .main h2") ?? document.querySelector<HTMLElement>(".main");
  if (!heading) return;
  heading.tabIndex = -1;
  heading.focus({ preventScroll: true });
}

/** F6: from the side (the presets, the side panel) to the page and back, to what's chosen there. */
export function switchSide() {
  const side = document.querySelector<HTMLElement>(".side");
  if (!side || side.contains(document.activeElement)) return focusPage();
  const all = [...side.querySelectorAll<HTMLElement>('.side-content [aria-current="true"], .presets [aria-current="true"], .fw-nav [aria-current], .side-content button, button')];
  const on = (s: string) => all.find((e) => e.matches(s) && e.checkVisibility());
  (on('[aria-current="true"]') ?? on(".presets .preset") ?? on("[aria-current]") ?? on("button"))?.focus();
}

/** After a button that takes its own page away: once the new page is drawn, focus its heading (unless something did). */
export const focusPageNext = () => setTimeout(() => focusLost() && focusPage());

/** While `busy`, controls are disabled, and a disabled control loses the focus: give it back when they work again. */
export function useKeepFocus(busy: boolean) {
  const last = useRef<HTMLElement | null>(null);
  useEffect(() => {
    // (a dialog's own box takes the focus when a control in it loses it: not where the person was)
    const seen = (e: FocusEvent) => {
      const el = e.target as HTMLElement;
      if (!el.matches(".modal")) last.current = el;
    };
    // left on purpose (a click elsewhere, a phone's keyboard put away): not given back. A control that is disabled or gone
    // didn't let it go itself
    const left = (e: FocusEvent) => {
      const el = e.target as HTMLElement;
      if (el === last.current && el.isConnected && !el.matches(":disabled") && e.relatedTarget == null && document.hasFocus()) last.current = null;
    };
    document.addEventListener("focusin", seen);
    document.addEventListener("focusout", left);
    return () => {
      document.removeEventListener("focusin", seen);
      document.removeEventListener("focusout", left);
    };
  }, []);
  useEffect(() => {
    if (busy) return;
    const el = last.current;
    const at = document.activeElement;
    if (el?.isConnected && (focusLost() || (at !== el && at?.matches(".modal") && at.contains(el)))) el.focus({ preventScroll: true });
  }, [busy]);
}

/** How far Page Up and Page Down go in a list of presets. */
const PAGE = 10;

/**
 * A list of presets as one place to Tab to (its row, then that row's More button), not one for each preset: Up, Down,
 * Page Up, Page Down, Home and End move through the rows. Rows are `li[data-index]`. The row to Tab to is the one last
 * used, else the active preset's, else the first.
 */
export function useRowFocus(rows: number[], current: number | null) {
  const [at, setAt] = useState<number | null>(null);
  const list = useRef<HTMLOListElement>(null);
  // another preset loaded: Tab goes there again
  useEffect(() => {
    if (!list.current?.contains(document.activeElement)) setAt(null);
  }, [current]);
  const stop = at != null && rows.includes(at) ? at : current != null && rows.includes(current) ? current : rows[0];
  const onFocus = useCallback((e: React.FocusEvent) => {
    const row = (e.target as HTMLElement).closest<HTMLElement>("li[data-index]");
    if (row) setAt(Number(row.dataset.index));
  }, []);
  const onKeyDown = useCallback((e: React.KeyboardEvent<HTMLOListElement>) => {
    if (e.ctrlKey || e.metaKey || e.altKey || e.shiftKey) return;
    const button = e.target as HTMLElement;
    const row = button.closest<HTMLElement>("li[data-index]");
    if (!row) return;
    const all = [...e.currentTarget.querySelectorAll<HTMLElement>("li[data-index]")];
    const i = all.indexOf(row);
    const to = { ArrowDown: i + 1, ArrowUp: i - 1, PageDown: i + PAGE, PageUp: i - PAGE, Home: 0, End: all.length - 1 }[e.key];
    if (to == null) return;
    e.preventDefault();
    // from a More button to the next one, from a preset to the next
    const what = button.closest(".preset-more") ? ".preset-more" : ".preset";
    all[Math.max(0, Math.min(all.length - 1, to))].querySelector<HTMLElement>(what)?.focus();
  }, []);
  return { list, tab: (row: number) => (row === stop ? 0 : -1), handlers: { onFocus, onKeyDown } };
}
