// Custom firmware: the pedal's screen, mirrored live (`fbsum` / `fb`, fw.rs `mirror`), with the remote (knob,
// buttons, footswitches; also the keyboard and the mouse wheel) and screenshots, each with an optional note, saved to
// Pictures/Open Stomp. Mirroring runs only while this page is shown.

import { useAnnounce } from "../announce";
import { CameraIcon, FolderOpenIcon } from "@phosphor-icons/react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef, useState } from "react";
import { fwJob, useFw } from "../fw";
import { REMOTE } from "./FwStatusPage";
import PedalFace, { type PedalModel } from "./PedalFace";
import "./Settings.css";
import { ask } from "../dialogs";
import { dateTime } from "../text";

const W = 320;
const H = 240;

/** Keyboard → the pedal's controls (not while typing in the note). */
const KEYS: Record<string, string> = {
  ArrowRight: "cw",
  ArrowDown: "cw",
  ArrowLeft: "ccw",
  ArrowUp: "ccw",
  Enter: "press",
  h: "hold",
  Backspace: "back",
  Escape: "back",
  "[": "fsl",
  "]": "fsr",
  "\\": "fsboth",
};

const ui = (action: string) => fwJob({ type: "ui", action, count: null });

interface Shot {
  name: string;
  note: string;
  time: number;
}

/** The screenshots in Pictures/Open Stomp with their notes, newest first; looked at again every 3 s and after a save
 * (`bump`). Images are fetched once each and kept as object URLs while the page is shown. */
function Screenshots({ bump }: { bump: number }) {
  const [shots, setShots] = useState<Shot[]>([]);
  const [urls, setUrls] = useState<Record<string, string>>({});
  const asked = useRef(new Set<string>());
  const made = useRef<string[]>([]);

  useEffect(() => {
    let live = true;
    const look = () =>
      invoke<Shot[]>("fw_screenshots")
        .then((l) => live && setShots(l))
        .catch(() => {});
    look();
    const t = setInterval(look, 3000);
    return () => {
      live = false;
      clearInterval(t);
    };
  }, [bump]);

  useEffect(() => {
    for (const s of shots) {
      if (asked.current.has(s.name)) continue;
      asked.current.add(s.name);
      invoke<ArrayBuffer>("fw_screenshot", { name: s.name })
        .then((buf) => {
          const u = URL.createObjectURL(new Blob([buf], { type: "image/png" }));
          made.current.push(u);
          setUrls((m) => ({ ...m, [s.name]: u }));
        })
        .catch(() => asked.current.delete(s.name));
    }
  }, [shots]);

  useEffect(() => () => made.current.forEach((u) => URL.revokeObjectURL(u)), []);

  const remove = async (name: string) => {
    if (!(await ask({ title: "Delete Screenshot?", text: `“${name.replace(/\.png$/, "")}” is deleted from Pictures/Open Stomp, with its note.`, yes: "Delete", danger: true, key: "screenshot-delete" }))) return;
    await invoke("fw_screenshot_delete", { name }).catch(() => {});
    setShots((l) => l.filter((s) => s.name !== name));
  };

  return (
    <section className="settings-group">
      <div className="settings-group-head">
        <h3>Your Screenshots</h3>
        <p>
          {shots.length ? `${shots.length} in Pictures/Open Stomp, newest first.` : "None yet. They're saved in Pictures/Open Stomp."}{" "}
          <button className="button button-small button-quiet" onClick={() => void invoke("fw_screenshots_open_folder").catch(() => {})}>
            <FolderOpenIcon size={15} /> Open Folder
          </button>
        </p>
      </div>
      <div className="fw-shots">
        {shots.map((s) => {
          const m = /(?:^|\n\s*\n)firmware: ([^\n]*)\s*$/.exec(s.note);
          const body = m ? s.note.slice(0, m.index).trim() : s.note;
          const fwv = m ? m[1].replace(/ model=\d+$/, "") : "";
          return (
            <figure key={s.name} className="fw-shot">
              {urls[s.name] ? <img src={urls[s.name]} alt={s.name} /> : <div className="fw-shot-img-wait" />}
              <figcaption>
                <div className="fw-shot-head">
                  <span className="faint">
                    {dateTime(s.time * 1000)}
                    {fwv && fwv !== "?" ? ` · ${fwv}` : ""}
                  </span>
                  <button className="button button-small button-quiet" title="Delete this screenshot" onClick={() => void remove(s.name)}>
                    Delete
                  </button>
                </div>
                {body && <p className="fw-shot-note">{body}</p>}
              </figcaption>
            </figure>
          );
        })}
      </div>
    </section>
  );
}

export default function FwScreen() {
  const canvas = useRef<HTMLCanvasElement>(null);
  const note = useFw((s) => s.screenNote);
  const disabled = useFw((s) => s.screenDisabled);
  const usb = useFw((s) => s.transport === "usb");
  // the pedal drawn: the model the firmware reports (`version … model=n`: 1 Dual Stomp, 2 Lite, 3 Tiny)
  const modelNo = useFw((s) => s.version?.match(/model=(\d+)/)?.[1] ?? "2");
  const pedalModel: PedalModel = modelNo === "1" ? "full" : modelNo === "3" ? "tiny" : "lite";
  const [text, setText] = useState("");
  const [saved, setSaved] = useState<{ path: string; error: boolean } | null>(null);
  useAnnounce(saved && (saved.error ? saved.path : "Screenshot saved"), saved?.error);
  const [bump, setBump] = useState(0);

  // mirror while shown: fetch the frame after each change
  useEffect(() => {
    invoke("fw_screen_watch", { on: true });
    let fetching = false;
    let again = false;
    const draw = async () => {
      if (fetching) {
        again = true;
        return;
      }
      fetching = true;
      do {
        again = false;
        const buf = await invoke<ArrayBuffer>("fw_screen");
        const c = canvas.current?.getContext("2d");
        if (c && buf.byteLength === W * H * 2) {
          const px = new DataView(buf);
          const img = c.createImageData(W, H);
          for (let i = 0, j = 0; i < W * H; i++, j += 4) {
            const p = px.getUint16(i * 2, true);
            const r = p >> 11, g = (p >> 5) & 63, b = p & 31;
            img.data[j] = (r << 3) | (r >> 2);
            img.data[j + 1] = (g << 2) | (g >> 4);
            img.data[j + 2] = (b << 3) | (b >> 2);
            img.data[j + 3] = 255;
          }
          c.putImageData(img, 0, 0);
        }
      } while (again);
      fetching = false;
    };
    const off = listen<number>("fw-screen", () => void draw());
    void draw();
    return () => {
      invoke("fw_screen_watch", { on: false });
      off.then((f) => f());
    };
  }, []);

  const save = async () => {
    try {
      const path = await invoke<string>("fw_screen_save", { note: text });
      setSaved({ path, error: false });
      setText("");
      setBump((b) => b + 1);
    } catch (e) {
      setSaved({ path: String(e), error: true });
    }
  };

  // the keyboard drives the pedal while this page is shown
  useEffect(() => {
    const down = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key === "s") {
        e.preventDefault();
        void save();
        return;
      }
      const t = e.target as HTMLElement;
      if (t.tagName === "TEXTAREA" || t.tagName === "INPUT" || e.ctrlKey || e.metaKey || e.altKey) return;
      const a = KEYS[e.key];
      if (a) {
        e.preventDefault();
        ui(a);
      }
    };
    window.addEventListener("keydown", down);
    return () => window.removeEventListener("keydown", down);
  });

  return (
    <div className="fw-page fw-screen-page">
      <header className="fw-head">
        <div>
          <h2 className="fw-title">Screen</h2>
          <p className="fw-sub">The pedal's screen, live, and its controls. Click them, drag round the EDIT knob, or use the keys shown on and beside them. The block buttons show which blocks are on. Switch blocks on the Sound page.</p>
        </div>
      </header>
      <div className="fw-screen-body">
        <div className="fw-screen-face">
          <PedalFace
            model={pedalModel}
            screen={
              <>
                <canvas ref={canvas} width={W} height={H} hidden={!usb || !!note} onWheel={(e) => ui(e.deltaY > 0 ? "cw" : "ccw")} />
                {/* while it can't be shown: why, and the way to turn it on, on the screen itself */}
                {(!usb || note) && (
                  <div className="pf-screen-msg">
                    <span>{!usb ? "The screen can be shown over USB only." : disabled ? "Screen sharing is off." : note}</span>
                    {usb && disabled && (
                      <button className="button button-small button-primary" onClick={() => fwJob({ type: "set", key: "screen_share", value: "1" })}>
                        Turn On Screen Sharing
                      </button>
                    )}
                    {usb && disabled && <span>Or on the pedal: Settings › USB and Bluetooth.</span>}
                  </div>
                )}
              </>
            }
          />
          {pedalModel === "tiny" && (
            <div className="fw-remote-extra" role="group" aria-label="The buttons the Tiny Stomp has on its screen">
              <span className="fw-remote-caption">On the Tiny Stomp's screen</span>
              {REMOTE.filter((r) => ["back", "hold", "sys", "savebtn", "geqbtn"].includes(r.action)).map((r) => (
                <button key={r.action} className="button button-small" title={r.title} onClick={() => ui(r.action)}>
                  {r.label}
                </button>
              ))}
            </div>
          )}
        </div>
        {/* beside the pedal: the note, the button, and what it saved, together and in sight */}
        <aside className="fw-screen-aside">
          <h3 className="fw-screen-aside-title">Screenshot</h3>
          <p className="faint">Saves the screen to Pictures/Open Stomp. Ctrl+S does the same. A note, if you write one, is saved with it.</p>
          <textarea className="fw-screen-note" rows={4} value={text} placeholder="Note (optional)" aria-label="Screenshot note" onChange={(e) => setText(e.target.value)} />
          <button
            className="button"
            disabled={!usb || !!note}
            title={!usb ? "Screenshots need the USB cable" : note ? "Turn on screen sharing first" : "Save the screen as it is now (Ctrl+S)"}
            onClick={() => void save()}
          >
            <CameraIcon size={15} /> Save Screenshot
          </button>
          {(!usb || note) && <p className="faint">{!usb ? "Screenshots need the USB cable." : "Turn on screen sharing to take one."}</p>}
          {saved && (
            <p className={saved.error ? "fw-tone-warn" : "faint"}>
              {saved.error ? saved.path : `Saved ${saved.path}`}
            </p>
          )}
        </aside>
      </div>
      <Screenshots bump={bump} />
    </div>
  );
}
