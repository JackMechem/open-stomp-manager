// What the knobs, sliders, faders and EQ curves share: showing the user's value while they move it, and scrolling.
import { type RefObject, useEffect, useRef, useState } from "react";

/** How far (px) a press must move before it becomes a drag (reordering the chain or the presets): a click wobbles. */
export const DRAG_START = 6;

/** How long a control keeps showing its own value after the last change: the pedal's echo arrives first. */
const SETTLE_MS = 300;

/**
 * A control's value while the user moves it. `local` is shown instead of the pedal's value (null: show the pedal's);
 * `change` shows a new value at once and sends at most one per animation frame (the newest); `release`, when the
 * user lets go, shows the pedal's value again once its echo has had time to arrive. Without that, a knob would jump
 * back to the old value for a moment after every change.
 */
export function useLiveValue(send: (v: number) => void) {
  const [local, setLocal] = useState<number | null>(null);
  const latest = useRef(send);
  latest.current = send;
  const pending = useRef<number | null>(null);
  const frame = useRef(0);
  const settle = useRef<ReturnType<typeof setTimeout>>(undefined);
  useEffect(() => () => (cancelAnimationFrame(frame.current), clearTimeout(settle.current)), []);

  const change = (v: number) => {
    setLocal(v);
    clearTimeout(settle.current);
    pending.current = v;
    if (!frame.current) {
      frame.current = requestAnimationFrame(() => {
        frame.current = 0;
        if (pending.current != null) latest.current(pending.current);
        pending.current = null;
      });
    }
  };
  const release = () => {
    clearTimeout(settle.current);
    settle.current = setTimeout(() => setLocal(null), SETTLE_MS);
  };
  return { local, change, release };
}

/**
 * Scrolling over the element calls `handler` (the latest one) instead of scrolling the page. That needs a
 * non-passive listener, which React's `onWheel` isn't.
 */
export function useWheel(ref: RefObject<Element | null>, handler: (e: WheelEvent) => void) {
  const latest = useRef(handler);
  latest.current = handler;
  useEffect(() => {
    const node = ref.current;
    const h = (e: Event) => latest.current(e as WheelEvent);
    node?.addEventListener("wheel", h, { passive: false });
    return () => node?.removeEventListener("wheel", h);
  }, [ref]);
}
