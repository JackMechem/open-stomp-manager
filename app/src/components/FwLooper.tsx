// The pedal's looper with the custom firmware (v45): the top bar's Looper button and its popup. The state in a colour
// (red recording, red / green overdubbing, green playing, grey stopped), where it is in the loop (moved on here between
// status lines, so the bar runs smoothly over Bluetooth too), the footswitches' jobs as big buttons, and the looper's
// settings. Keys while it's open: R record / play / overdub, S stop / play, U undo / redo, Delete clear.

import { ArrowClockwiseIcon, ArrowCounterClockwiseIcon, CassetteTapeIcon, PlayIcon, RecordIcon, StopIcon, TrashIcon } from "@phosphor-icons/react";
import { useEffect, useRef, useState } from "react";
import { fwJob, num, setFwUi, useFw, useFwStatus, useFwUi } from "../fw";
import { LOOP_STATES, SETTINGS_GROUPS, loopSeconds } from "../fwParams";
import { ask } from "../dialogs";
import { Modal } from "./Modal";
import { Row } from "./FwSettings";
import "./Tools.css";
import "./Settings.css";

/** The loop memory: one mono loop up to this long (main.c LOOP_CAP). */
const LOOP_MAX_MS = 151_000;

type Action = "a" | "b" | "undo" | "clear";
const go = (action: Action) => fwJob({ type: "loop", action });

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

/** The looper's state from the status line, and what its two footswitches would do now. */
function useLoop() {
  const f = useFwStatus();
  const overdubAfter = useFw((s) => (s.settings.loop_after ?? 0) > 0.5);
  const state = f.loop;
  const undo = num(f, "loop_undo") ?? 0;
  const a = state === "empty" ? "Record" : state === "rec" ? (overdubAfter ? "Overdub" : "Play") : state === "play" ? "Overdub" : "Play";
  const b = state === "stop" ? "Play" : "Stop";
  return { state, len: num(f, "loop_len_ms"), pos: num(f, "loop_pos_ms"), canUndo: (undo & 1) !== 0, canRedo: (undo & 2) !== 0, a, b };
}

const clear = async () => {
  if (await ask({ title: "Clear the Loop?", text: "The loop and its overdubs are gone. This can't be undone.", yes: "Clear", danger: true, key: "loop-clear" })) go("clear");
};

/** The top bar's Looper button: opens the popup; lit while the loop records, overdubs or plays. */
export function FwLooperButton() {
  const open = useFwUi((s) => s.looper);
  const state = useFwStatus().loop;
  if (state == null) return null;
  const on = state === "rec" || state === "dub" || state === "play";
  return (
    <button className={`tool-button ${on ? "tool-button-on" : ""}`} aria-pressed={open} title="The pedal's looper" onClick={() => setFwUi({ looper: !open })}>
      <CassetteTapeIcon size={17} />
      Looper
      {on && <span className={`tool-button-light ${state === "play" ? "" : "tool-button-light-rec"}`} aria-label={LOOP_STATES[state]} />}
    </button>
  );
}

/** The Looper popup. Closing it leaves the loop as it is. */
export function FwLooperPopup() {
  const open = useFwUi((s) => s.looper);
  const busy = useFw((s) => s.busy != null);
  const { state, len, pos, canUndo, canRedo, a, b } = useLoop();
  const at = useLoopPosition(state, pos, len);
  const settings = SETTINGS_GROUPS.find((g) => g.title === "Looper")?.settings ?? [];
  const show = open && state != null;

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
      else if (k === "u" && (canUndo || canRedo)) go("undo");
      else if ((k === "delete" || k === "backspace") && state !== "empty") void clear();
      else return;
      e.preventDefault();
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [show, busy, canUndo, canRedo, state]);

  if (!show) return null;
  const recording = state === "rec";
  const frac = at == null ? 0 : recording ? at / LOOP_MAX_MS : len ? at / len : 0;
  const time = state === "empty" ? "" : recording ? `${loopSeconds(at)} of ${loopSeconds(LOOP_MAX_MS)} at most` : `${loopSeconds(at)} / ${loopSeconds(len)}`;
  const sub =
    state === "empty"
      ? "Nothing recorded"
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
        <div className={`looper-progress looper-progress-${state}`} role="progressbar" aria-label="Where the loop is" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(frac * 100)}>
          <span style={{ width: `${Math.max(0, Math.min(1, frac)) * 100}%` }} />
        </div>
        <div className="looper-buttons">
          <button className="button button-primary looper-big" disabled={busy} title="Record / play / overdub (the left looper footswitch) · R" onClick={() => go("a")}>
            {a === "Play" ? <PlayIcon size={17} weight="fill" /> : <RecordIcon size={17} weight="fill" />} {a}
          </button>
          <button className="button looper-big" disabled={busy || state === "empty"} title="Stop / play from the start (the right looper footswitch) · S" onClick={() => go("b")}>
            {b === "Play" ? <PlayIcon size={17} weight="fill" /> : <StopIcon size={17} weight="fill" />} {b}
          </button>
          <button className="button" disabled={busy || !(canUndo || canRedo)} title="Undo or redo the last overdub (hold the left looper footswitch) · U" onClick={() => go("undo")}>
            {canRedo && !canUndo ? <ArrowClockwiseIcon size={15} weight="bold" /> : <ArrowCounterClockwiseIcon size={15} weight="bold" />}
            {canRedo && !canUndo ? "Redo" : "Undo"}
          </button>
          <button className="button button-danger-quiet" disabled={busy || state === "empty"} title="Clear the loop (hold the right looper footswitch) · Delete" onClick={() => void clear()}>
            <TrashIcon size={15} /> Clear
          </button>
        </div>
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
