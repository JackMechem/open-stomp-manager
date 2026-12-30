// The pedal's looper with the custom firmware (v45): the top bar's Looper button and its popup. The state in a colour
// (red recording, red / green overdubbing, green playing, grey stopped), where it is in the loop (moved on here between
// status lines, so the bar runs smoothly over Bluetooth too), the footswitches' jobs as big buttons, and the looper's
// settings. Keys while it's open: R record / play / overdub, S stop / play, U undo / redo, Delete clear.
// Build 140: several undo levels (Undo and Redo apart), half speed and reverse, the loop's waveform, and the loop as
// a WAV file (USB).

import {
  ArrowClockwiseIcon,
  ArrowCounterClockwiseIcon,
  CassetteTapeIcon,
  DownloadSimpleIcon,
  PlayIcon,
  RecordIcon,
  RewindIcon,
  StopIcon,
  TrashIcon,
  UploadSimpleIcon,
} from "@phosphor-icons/react";
import { open as openFile, save as saveFile } from "@tauri-apps/plugin-dialog";
import { useEffect, useRef, useState } from "react";
import { type LoopAction, fwJob, num, setFwUi, useFw, useFwStatus, useFwUi } from "../fw";
import { buildOf } from "../fwData";
import { LOOPER_BUILD, LOOP_STATES, SETTINGS_GROUPS, loopSeconds } from "../fwParams";
import { useAnnounceChange } from "../announce";
import { ask } from "../dialogs";
import { Modal } from "./Modal";
import { Row } from "./FwSettings";
import "./Tools.css";
import "./Settings.css";
import { useLegacyLayout } from "./SideContent";

/** The loop memory: one mono loop up to this long (main.c LOOP_CAP; build 140: 0x637000 samples). */
const LOOP_MAX_MS = 151_000;
const LOOP_MAX_MS_140 = 135_765;

const go = (action: LoopAction) => fwJob({ type: "loop", action });

/** Where the loop is now, in ms: the last status line's position, moved on by the time since it came while the loop
 * runs (playing or overdubbing wraps at the length; recording counts up). */
function useLoopPosition(state: string | undefined, pos: number | null, len: number | null) {
  const [now, setNow] = useState(() => performance.now());
  const at = useRef({ pos, state, t: performance.now() });
  // a new status line (or state): count on from it
  if (at.current.pos !== pos || at.current.state !== state) at.current = { pos, state, t: performance.now() };
  const running = state === "play" || state === "dub" || state === "rec";
  useEffect(() => {
    if (!running) return;
    let id = 0;
    const tick = () => {
      setNow(performance.now());
      id = requestAnimationFrame(tick);
    };
    id = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(id);
  }, [running]);
  if (at.current.pos == null) return null;
  if (!running) return at.current.pos;
  const p = at.current.pos + (now - at.current.t);
  if (state === "rec") return Math.min(p, LOOP_MAX_MS);
  return len ? p % len : p;
}

/** The loop's waveform (240 peaks), the part played so far lit. */
function Wave({ peaks, frac, state }: { peaks: number[]; frac: number; state: string }) {
  const n = peaks.length;
  const lit = Math.round(Math.max(0, Math.min(1, frac)) * n);
  const bar = (i: number) => {
    const h = Math.max(1, (peaks[i] / 255) * 40);
    return `M${i + 0.5} ${24 - h / 2}v${h}`;
  };
  const played = peaks.slice(0, lit).map((_, i) => bar(i)).join("");
  const rest = peaks.slice(lit).map((_, i) => bar(i + lit)).join("");
  return (
    <svg className={`looper-wave looper-wave-${state}`} viewBox={`0 0 ${n} 48`} preserveAspectRatio="none" role="img" aria-label="The loop's waveform">
      <path className="looper-wave-rest" d={rest} />
      <path className="looper-wave-played" d={played} />
    </svg>
  );
}

/** The looper's state from the status line, and what its two footswitches would do now. */
function useLoop() {
  const f = useFwStatus();
  const overdubAfter = useFw((s) => (s.settings.loop_after ?? 0) > 0.5);
  const state = f.loop;
  const undo = num(f, "loop_undo") ?? 0;
  // build 140: how many levels of each, and reverse (1) / half speed (2) / stopping (4)
  const levels = f.loop_levels?.split("/").map(Number) ?? null;
  const play = num(f, "loop_play");
  const a =
    state === "empty"
      ? "Record"
      : state === "arm"
        ? "Record Now"
        : state === "rec"
          ? overdubAfter
            ? "Overdub"
            : "Play"
          : state === "play"
            ? "Overdub"
            : "Play";
  const b = state === "stop" ? "Play" : state === "arm" ? "Cancel" : "Stop";
  return {
    state,
    len: num(f, "loop_len_ms"),
    pos: num(f, "loop_pos_ms"),
    canUndo: (undo & 1) !== 0,
    canRedo: (undo & 2) !== 0,
    levels,
    rev: play != null && (play & 1) !== 0,
    half: play != null && (play & 2) !== 0,
    stopping: play != null && (play & 4) !== 0,
    newer: play != null,
    a,
    b,
  };
}

const saveLoop = async () => {
  const path = await saveFile({ title: "Save the Loop", defaultPath: "loop.wav", filters: [{ name: "WAV audio", extensions: ["wav"] }] });
  if (path) fwJob({ type: "loopSave", path });
};

const loadLoop = async (state: string | undefined) => {
  if (state !== "empty" && !(await ask({ title: "Replace the Loop?", text: "The loop and its overdubs are replaced by the file. This can't be undone.", yes: "Load", danger: true, key: "loop-load" }))) return;
  const path = await openFile({ title: "Load a Loop", multiple: false, directory: false, filters: [{ name: "WAV audio", extensions: ["wav", "wave"] }] });
  if (typeof path === "string") fwJob({ type: "loopLoad", path });
};

const clear = async () => {
  if (await ask({ title: "Clear the Loop?", text: "The loop and its overdubs are gone. This can't be undone.", yes: "Clear", danger: true, key: "loop-clear" })) go("clear");
};

/** The top bar's Looper button: opens the popup; lit while the loop records, overdubs or plays. */
export function FwLooperButton() {
  const legacy = useLegacyLayout();
  const open = useFwUi((s) => s.looper);
  const state = useFwStatus().loop;
  if (state == null) return null;
  const on = state === "rec" || state === "dub" || state === "play";
  return (
    <button className={`tool-button ${on ? "tool-button-on" : ""}`} aria-pressed={open} title={legacy ? "The pedal's looper" : undefined} onClick={() => setFwUi({ looper: !open })}>
      <CassetteTapeIcon size={17} />
      <span className="tool-label">Looper</span>
      {on && <span className={`tool-button-light ${state === "play" ? "" : "tool-button-light-rec"}`} aria-label={LOOP_STATES[state]} />}
    </button>
  );
}

/** The Looper popup. Closing it leaves the loop as it is. */
export function FwLooperPopup() {
  const open = useFwUi((s) => s.looper);
  const busy = useFw((s) => s.busy != null);
  const usb = useFw((s) => s.transport === "usb");
  const build = useFw((s) => buildOf(s.version));
  const wave = useFw((s) => s.loopWave);
  const { state, len, pos, canUndo, canRedo, levels, rev, half, stopping, newer, a, b } = useLoop();
  const files = newer && usb && (build ?? 0) >= LOOPER_BUILD;
  const at = useLoopPosition(state, pos, len);
  const settings = SETTINGS_GROUPS.find((g) => g.title === "Looper")?.settings ?? [];
  const show = open && state != null;
  useAnnounceChange(show ? `Looper: ${LOOP_STATES[state] ?? state}` : null);

  // keys while it's open (not while typing in a field)
  useEffect(() => {
    if (!show) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.ctrlKey || e.metaKey || e.altKey || busy) return;
      const t = e.target as HTMLElement | null;
      if (t && (t.tagName === "INPUT" || t.tagName === "SELECT" || t.tagName === "TEXTAREA")) return;
      const k = e.key.toLowerCase();
      if (k === "r") go("a");
      else if (k === "s") go("b");
      else if (k === "u" && (canUndo || canRedo)) go(newer && !canUndo ? "redo" : "undo");
      else if ((k === "delete" || k === "backspace") && state !== "empty") void clear();
      else return;
      e.preventDefault();
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [show, busy, canUndo, canRedo, state]);

  if (!show) return null;
  const recording = state === "rec";
  const max = newer ? LOOP_MAX_MS_140 : LOOP_MAX_MS;
  const frac = at == null ? 0 : recording ? at / max : len ? at / len : 0;
  const shown = rev && at != null && len ? len - at : at;
  const time =
    state === "empty" || state === "arm"
      ? ""
      : recording
        ? `${loopSeconds(at)} of ${loopSeconds(max)} at most`
        : `${[rev && "Reverse", half && "Half speed"].filter(Boolean).join(", ")}${rev || half ? " · " : ""}${loopSeconds(shown)} / ${loopSeconds(len)}`;
  const u = levels?.[0] ?? 0;
  const r = levels?.[1] ?? 0;
  const sub =
    state === "empty"
      ? "Nothing recorded"
      : state === "arm"
        ? "Recording starts when you play, or on the next bar"
        : stopping
          ? "Stopping"
          : levels
            ? recording
              ? "Recording the loop"
              : u + r === 0
                ? "One layer"
                : `${u} to undo, ${r} to redo`
            : canUndo
        ? "Undo takes off the last overdub"
        : canRedo
          ? "Redo puts the last overdub back"
          : recording
            ? "Recording the loop"
            : "One layer";
  return (
    <Modal title="Looper" onClose={() => setFwUi({ looper: false })} className="tool-popup looper-popup">
      <div className="tool">
        <div className={`looper-band looper-${state}`}>
          <div className={`tool-state ${state === "rec" || state === "dub" ? "tool-state-rec" : state === "play" ? "tool-state-play" : ""}`}>
            <span className="tool-state-light" />
            <div>
              <div className="tool-big">{LOOP_STATES[state] ?? state}</div>
              <div className="tool-sub">{sub}</div>
            </div>
          </div>
          <span className="looper-time">{time}</span>
        </div>
        {wave.length > 0 && !recording && state !== "empty" ? (
          <Wave peaks={wave} frac={rev ? 1 - frac : frac} state={state} />
        ) : (
          <div className={`looper-progress looper-progress-${state}`} role="progressbar" aria-label="Where the loop is" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(frac * 100)}>
            <span style={{ width: `${Math.max(0, Math.min(1, frac)) * 100}%` }} />
          </div>
        )}
        <div className="looper-buttons">
          <button className="button button-primary looper-big" disabled={busy} title="Record / play / overdub (the left looper footswitch) · R" onClick={() => go("a")}>
            {a === "Play" ? <PlayIcon size={17} weight="fill" /> : <RecordIcon size={17} weight="fill" />} {a}
          </button>
          <button className="button looper-big" disabled={busy || state === "empty"} title="Stop / play from the start (the right looper footswitch) · S" onClick={() => go("b")}>
            {b === "Play" ? <PlayIcon size={17} weight="fill" /> : <StopIcon size={17} weight="fill" />} {b}
          </button>
          {newer ? (
            <>
              <button className="button" disabled={busy || !canUndo} title="Undo the last overdub, then the one before (hold the left looper footswitch) · U" onClick={() => go("undo")}>
                <ArrowCounterClockwiseIcon size={15} weight="bold" /> Undo
              </button>
              <button className="button" disabled={busy || !canRedo} title="Put back what Undo took off" onClick={() => go("redo")}>
                <ArrowClockwiseIcon size={15} weight="bold" /> Redo
              </button>
            </>
          ) : (
            <button className="button" disabled={busy || !(canUndo || canRedo)} title="Undo or redo the last overdub (hold the left looper footswitch) · U" onClick={() => go("undo")}>
              {canRedo && !canUndo ? <ArrowClockwiseIcon size={15} weight="bold" /> : <ArrowCounterClockwiseIcon size={15} weight="bold" />}
              {canRedo && !canUndo ? "Redo" : "Undo"}
            </button>
          )}
          <button className="button button-danger-quiet" disabled={busy || state === "empty"} title="Clear the loop (hold the right looper footswitch) · Delete" onClick={() => void clear()}>
            <TrashIcon size={15} /> Clear
          </button>
        </div>
        {newer && (
          <div className="looper-buttons">
            <button className={`button ${half ? "looper-toggle-on" : ""}`} aria-pressed={half} disabled={busy} title="Play the loop at half speed, an octave down" onClick={() => go(half ? "half off" : "half on")}>
              ½ Half Speed
            </button>
            <button className={`button ${rev ? "looper-toggle-on" : ""}`} aria-pressed={rev} disabled={busy} title="Play the loop backwards" onClick={() => go(rev ? "rev off" : "rev on")}>
              <RewindIcon size={15} /> Reverse
            </button>
            {files && (
              <>
                <button className="button" disabled={busy || state === "empty" || state === "rec" || state === "arm"} title="Save the loop as it plays now as a WAV file" onClick={() => void saveLoop()}>
                  <DownloadSimpleIcon size={15} /> Save WAV
                </button>
                <button className="button" disabled={busy || state === "rec"} title="Load a WAV file as the loop (a backing track); it replaces the loop" onClick={() => void loadLoop(state)}>
                  <UploadSimpleIcon size={15} /> Load WAV
                </button>
              </>
            )}
          </div>
        )}
        {settings.length > 0 && (
          <div className="looper-settings">
            {settings.map((s) => (
              <Row key={`${s.key}.${s.bit ?? ""}`} s={s} />
            ))}
          </div>
        )}
      </div>
    </Modal>
  );
}
