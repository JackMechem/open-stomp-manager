import { useEffect, useRef } from "react";
import { isPhone } from "../ui";

const show = (el: HTMLElement | null) => {
  const smooth = !window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  // (a phone has room for little more than the panel: from its top)
  el?.scrollIntoView({ block: isPhone() ? "start" : "nearest", behavior: smooth ? "smooth" : "auto" });
};

/** A panel that follows a choice (the block picked in the chain): when `key` changes, scroll just enough to show
 *  the whole panel (not on the first render, so opening a page never scrolls by itself). */
export function useReveal<T extends HTMLElement>(key: unknown) {
  const ref = useRef<T>(null);
  const first = useRef(true);
  useEffect(() => {
    if (first.current) {
      first.current = false;
      return;
    }
    // after the new panel has laid out
    const id = requestAnimationFrame(() => show(ref.current));
    return () => cancelAnimationFrame(id);
  }, [key]);
  // on a phone the panel is out of sight below the chain: tapping the block already picked goes to it too
  useEffect(() => {
    const onClick = (e: MouseEvent) => isPhone() && (e.target as Element).closest(".block-selected .block-pick") && show(ref.current);
    document.addEventListener("click", onClick);
    return () => document.removeEventListener("click", onClick);
  }, []);
  return ref;
}
