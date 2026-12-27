// The web page's start: checks the browser, starts the Rust side, then the app itself (../app/src/main.tsx) as it is.

import { createRoot } from "react-dom/client";
import "../../app/src/styles/global.css";
import { can } from "./devices";
import { ConnectBar, FolderDialog } from "./Bar";
import { onStorageTrouble } from "./fs";
import { on, startManager } from "./manager";

function stop(title: string, text: string) {
  createRoot(document.getElementById("root")!).render(
    <div className="web-stop">
      <h1>{title}</h1>
      <p>{text}</p>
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
  await navigator.serviceWorker.register("sw.js");
  await navigator.serviceWorker.ready;
  location.reload();
  return new Promise(() => {});
}

/** Writing firmware: closing the page would leave the pedal half done. */
let flashing = false;
on("install-flash", (e) => (flashing = (e.payload as { stage?: string } | null)?.stage === "flashing"));
window.addEventListener("beforeunload", (e) => flashing && e.preventDefault());

async function main() {
  if (!can.serial && !can.ble && !can.midi)
    return stop("This browser can't reach a pedal", "The Manager needs Chrome, Edge or a recent Firefox on a computer, or Chrome on an Android phone. No browser on an iPhone or iPad can do it, and neither can Safari on a Mac. The desktop app works on every computer.");
  if (!(await isolated())) return stop("The Manager couldn't start", "The browser didn't allow this page the shared memory it needs. Reload the page; if that doesn't help, try without private browsing or extensions.");
  sessionStorage.removeItem("open-stomp.isolating");
  onStorageTrouble((why) => console.error("files aren't kept:", why));
  createRoot(document.getElementById("web-bar")!).render(
    <>
      <ConnectBar />
      <FolderDialog />
    </>,
  );
  await startManager(crashed);
  await import("../../app/src/main");
}
main().catch((e) => {
  console.error(e);
  stop("The Manager couldn't start", String((e as Error).message ?? e));
});
