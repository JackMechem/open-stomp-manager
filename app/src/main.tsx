import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
// first, so component styles can override the base ones
import "./styles/global.css";
import App from "./App";
import { startPrefs } from "./prefs";
import { connectStore } from "./store";
import { checkRelease } from "./fwRelease";
import { startPassthroughEvents } from "./passthrough";

startPrefs();
startPassthroughEvents();

// the focus ring for the keyboard only: WebKitGTK shows :focus-visible on a button that was clicked too, so a click
// marks the page as pointed at (global.css) until a key is pressed
window.addEventListener("pointerdown", () => document.documentElement.setAttribute("data-pointer", ""), true);
window.addEventListener("keydown", (e) => e.key === "Tab" && document.documentElement.removeAttribute("data-pointer"), true);

// arrow keys in every row of tabs and single choice (role tablist / radiogroup): to the next or previous one, choosing
// it, wrapping round; Home and End to the ends. One handler for the whole app, so each group needn't have its own
document.addEventListener("keydown", (e) => {
  const item = e.target as HTMLElement;
  const role = item.getAttribute?.("role");
  if ((role !== "radio" && role !== "tab") || e.altKey || e.ctrlKey || e.metaKey) return;
  const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
  if (step == null && e.key !== "Home" && e.key !== "End") return;
  const group = item.closest(role === "tab" ? '[role="tablist"]' : '[role="radiogroup"]');
  if (!group) return;
  const items = [...group.querySelectorAll<HTMLElement>(`[role="${role}"]`)].filter((el) => !(el as HTMLButtonElement).disabled);
  const at = items.indexOf(item);
  if (at < 0 || items.length < 2) return;
  const next = e.key === "Home" ? items[0] : e.key === "End" ? items[items.length - 1] : items[(at + step! + items.length) % items.length];
  e.preventDefault();
  e.stopPropagation();
  next.focus();
  next.click();
});

// a button that goes grey while the pedal works (Import, Save) loses the keyboard's focus: it gets it back when it can be
// used again, unless something else was focused or clicked meanwhile
let focused: HTMLElement | null = null;
document.addEventListener("focusin", (e) => (focused = e.target as HTMLElement));
document.addEventListener("pointerdown", () => (focused = null), true);
new MutationObserver((changes) => {
  if (!focused || (document.activeElement && document.activeElement !== document.body)) return;
  if (changes.some((c) => c.target === focused) && !(focused as HTMLButtonElement).disabled) focused.focus({ preventScroll: true });
}).observe(document.documentElement, { subtree: true, attributeFilter: ["disabled"] });

connectStore().catch((e) => console.error("could not reach the Rust side", e));
// the newest Open Stomp firmware release (fwRelease.ts): shown by the version when the pedal runs an older one
void checkRelease();

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);

