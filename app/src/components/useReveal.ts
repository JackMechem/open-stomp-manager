import { useEffect, useRef } from "react";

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
    const smooth = !window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    // after the new panel has laid out
    const id = requestAnimationFrame(() => ref.current?.scrollIntoView({ block: "nearest", behavior: smooth ? "smooth" : "auto" }));
    return () => cancelAnimationFrame(id);
  }, [key]);
  return ref;
}
