// The web page's start: checks the browser, starts the Rust side, then the app itself (../app/src/main.tsx) as it is.

import { createRoot } from "react-dom/client";
import "../../app/src/styles/global.css";
import { can } from "./devices";
import { FolderDialog } from "./Bar";
import { onStorageTrouble } from "./fs";
import { on, startManager } from "./manager";

/** An iPhone or iPad (an iPad's browsers call it a Mac, but no Mac has a touch screen). */
const APPLE_TOUCH = /iPhone|iPad|iPod/.test(navigator.userAgent) || (/Macintosh/.test(navigator.userAgent) && navigator.maxTouchPoints > 1);

function stop(title: string, text: string) {
  createRoot(document.getElementById("root")!).render(
    <div className="web-stop">
      <h1>{title}</h1>
      <p>{text}</p>
      {APPLE_TOUCH && (
        <p>
          On an iPhone or iPad, the Manager runs in the free MIDIWeb Browser app. <a href="https://open-stomp.dev/ios">How to set it up</a>
        </p>
      )}
    </div>,
  );
}

function crashed(text: string) {
  if (document.querySelector(".web-crash")) return;
  const el = document.body.appendChild(document.createElement("div"));
  createRoot(el).render(
    <div className="web-crash" role="alert">
      <span title={text}>The Manager stopped working. Reload the page to go on.</span>
      <button className="button button-primary" onClick={() => location.reload()}>
        Reload
      </button>
    </div>,
  );
}

/** Threads need shared memory, which a browser only gives a page with two headers. GitHub Pages can't send them, so a
 *  service worker adds them (public/sw.js): the first visit loads twice. */
async function isolated(): Promise<boolean> {
  if (window.crossOriginIsolated) return true;
  if (!("serviceWorker" in navigator) || sessionStorage.getItem("open-stomp.isolating")) return false;
  sessionStorage.setItem("open-stomp.isolating", "1");
  const reg = await navigator.serviceWorker.register("sw.js");
  await navigator.serviceWorker.ready;
  await reg.update().catch(() => {});
  // (an older one from an earlier visit: the new one first)
  const next = reg.installing ?? reg.waiting;
  if (next && next.state !== "activated")
    await Promise.race([new Promise((ok) => next.addEventListener("statechange", () => next.state === "activated" && ok(0))), new Promise((ok) => setTimeout(ok, 5000))]);
  location.reload();
  return new Promise(() => {});
}

/** Writing firmware: closing the page would leave the pedal half done. */
let flashing = false;
on("install-flash", (e) => (flashing = (e.payload as { stage?: string } | null)?.stage === "flashing"));
window.addEventListener("beforeunload", (e) => flashing && e.preventDefault());

async function main() {
  if (!can.serial && !can.ble && !can.midi)
    return stop("This browser can't reach a pedal", APPLE_TOUCH ? "Safari and the other ordinary browsers on an iPhone or iPad don't let a page talk to the pedal." : "The Manager needs Chrome, Edge or a recent Firefox on a computer, or Chrome on an Android phone. Safari on a Mac can't do it. The desktop app works on every computer.");
  if (!(await isolated())) return stop("The Manager couldn't start", "The browser didn't allow this page the shared memory it needs. Reload the page; if that doesn't help, try without private browsing or extensions." + ("serviceWorker" in navigator ? "" : " (This browser has no service workers.)"));
  sessionStorage.removeItem("open-stomp.isolating");
  onStorageTrouble((why) => console.error("files aren't kept:", why));
  await startManager(crashed);
  await import("../../app/src/main");
  const { Connect } = await import("./Connect");
  createRoot(document.getElementById("web-bar")!).render(
    <>
      <Connect />
      <FolderDialog />
    </>,
  );
}
main().catch((e) => {
  console.error(e);
  stop("The Manager couldn't start", String((e as Error).message ?? e));
});
