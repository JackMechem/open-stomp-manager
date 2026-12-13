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

connectStore().catch((e) => console.error("could not reach the Rust side", e));
// the newest Open Stomp firmware release (fwRelease.ts): shown by the version when the pedal runs an older one
void checkRelease();

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);

