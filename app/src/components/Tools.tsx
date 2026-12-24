// The pedal's tuner, looper and drum machine, each in a popup. A popup opens when the pedal brings
// that tool up (the tuner switched on, the display turned to the looper or drum page) and from the
// top bar's buttons; it closes again when the pedal leaves it.

import { ArrowCounterClockwiseIcon, PlayIcon, RecordIcon, StopIcon, TrashIcon } from "@phosphor-icons/react";
import { useEffect, useRef, useState } from "react";
import { send, useEditable, useReadOnlyReason, useStore } from "../store";
import { closeTool, openTool, useUi, type Tool } from "../ui";
import { useAnnounceChange } from "../announce";
import { Message, Modal } from "./Modal";
import Slider from "./Slider";
import SpokenTuning from "./SpokenTuning";
import "./Tools.css";

const num = (v: number) => String(v);
const LOOP = 8;
const DRUM = 9;

/** −50…+50 cents as a needle on a scale, with the in-tune zone (±5) marked. */
export function CentsMeter({ cents, live }: { cents: number | null; live: boolean }) {
  const pos = live && cents != null ? 50 + Math.max(-50, Math.min(50, cents)) : null;
  const tone = cents == null ? "" : Math.abs(cents) <= 5 ? "in-tune" : "";
  return (
    <div className={`cents ${live ? "" : "cents-idle"}`} aria-hidden>
      <span className="cents-zone" />
      <span className="cents-zero" />
      {pos != null && <span className={`cents-needle ${tone}`} style={{ left: `${pos}%` }} />}
      <span className="cents-scale">
        <span>−50 cents</span>
        <span>0</span>
        <span>+50 cents</span>
      </span>
    </div>
  );
}

function Tuner() {
  const t = useStore((s) => s.sections.extras?.tuner);
  const editable = useEditable();
  if (!t) return null;
  const live = t.detected && t.note != null;
  const inTune = live && t.cents != null && Math.abs(t.cents) <= 5;
  const status = inTune ? "In tune" : (t.cents ?? 0) < 0 ? "Flat" : "Sharp";
  return (
    <div className="tool">
      <div className={`tuner ${inTune ? "tuner-in" : ""}`}>
        {live ? (
          <>
            <span className="tuner-note">{t.note}</span>
            <div className="tuner-read">
              <span className="tuner-cents">{t.cents != null ? `${t.cents > 0 ? "+" : ""}${t.cents} cents` : ""}</span>
              <span className="tuner-status">{status}</span>
            </div>
          </>
        ) : (
          <span className="tuner-idle">{t.active ? "Play a string" : "The tuner is off."}</span>
        )}
      </div>
      <CentsMeter cents={t.cents} live={live} />
      <div className="tool-buttons tool-end tuner-foot">
        <SpokenTuning note={live ? t.note : null} cents={t.cents} />
        <button className={`button ${t.active ? "" : "button-primary"}`} disabled={!editable} onClick={() => send({ type: "setTuner", on: !t.active })}>
          {t.active ? "Turn Off" : "Turn On"}
        </button>
      </div>
    </div>
  );
}

function Looper() {
  const l = useStore((s) => s.sections.extras?.looper);
  const editable = useEditable();
  // recording, playing, stopped: from here or by the footswitches
  useAnnounceChange(l && `Looper: ${l.stateName}`);
  if (!l) return null;

  const main =
    l.state === 0 || l.state === 4
      ? { text: "Record", Icon: RecordIcon }
      : l.state === 1
        ? { text: "Play", Icon: PlayIcon }
        : l.state === 2
          ? { text: "Overdub", Icon: RecordIcon }
          : { text: "Play", Icon: PlayIcon };
  const layers = l.layers === 1 ? "An overdub on top; Undo removes it" : l.layers === 2 ? "One layer" : "Nothing recorded";
  const recording = l.state === 1 || l.state === 3;

  return (
    <div className="tool">
      <div className={`tool-state ${recording ? "tool-state-rec" : l.state === 2 ? "tool-state-play" : ""}`}>
        <span className="tool-state-light" />
        <div>
          <div className="tool-big">{l.stateName}</div>
          <div className="tool-sub">{layers}</div>
        </div>
      </div>
      <div className="tool-buttons">
        <button className="button button-primary" disabled={!editable} onClick={() => send({ type: "looperButton", button: "recPlayDub" })}>
          <main.Icon size={15} weight="fill" /> {main.text}
        </button>
        <button className="button" disabled={!editable} onClick={() => send({ type: "looperButton", button: "stop" })}>
          <StopIcon size={15} weight="fill" /> Stop
        </button>
        <button className="button" disabled={!editable} title="Undo or redo the last overdub" onClick={() => send({ type: "looperButton", button: "undoRedo" })}>
          <ArrowCounterClockwiseIcon size={15} weight="bold" /> Undo
        </button>
        <button className="button button-danger-quiet" disabled={!editable} onClick={() => send({ type: "looperButton", button: "clear" })}>
          <TrashIcon size={15} /> Clear
        </button>
      </div>
      <div className="tool-sliders">
        <Slider label="Record Level" value={l.recLevel} disabled={!editable} format={num} onChange={(v) => send({ type: "setLooper", recLevel: v })} />
        <Slider label="Playback Level" value={l.playLevel} disabled={!editable} format={num} onChange={(v) => send({ type: "setLooper", playLevel: v })} />
      </div>
      <div className="tool-options">
        <button
          className="switch"
          role="switch"
          aria-checked={l.sync ?? false}
          disabled={!editable || l.sync == null}
          onClick={() => send({ type: "setLooper", sync: !l.sync })}
        >
          <span className="switch-track">
            <span className="switch-knob" />
          </span>
          Loop Sync
        </button>
        <div className="segmented">
          <span className="segmented-label">Mode</span>
          <div className="choice-options" role="radiogroup" aria-label="Loop mode">
          {["NR", "AR"].map((m, i) => (
            <button
              key={m}
              role="radio"
              aria-checked={l.mode != null && (l.mode === 0) === (i === 0)}
              disabled={!editable || l.mode == null}
              onClick={() => send({ type: "setLooper", arMode: i === 1 })}
            >
              {m}
            </button>
          ))}
          </div>
        </div>
      </div>
    </div>
  );
}

function Drums() {
  const d = useStore((s) => s.sections.extras?.drum);
  const editable = useEditable();
  const styles = useStore((s) => s.sections.catalog?.drumStyles ?? []);
  const [style, setStyle] = useState(() => Math.floor((d?.pattern ?? 0) / 10));
  // show the style of a pattern picked on the pedal
  const pattern = d?.pattern;
  useEffect(() => {
    if (pattern != null) setStyle(Math.floor(pattern / 10));
  }, [pattern]);
  if (!d) return null;
  const patterns = styles[style]?.[1] ?? [];
  return (
    <div className="tool">
      <div className="drum-top">
        <div className={`tool-state ${d.playing ? "tool-state-play" : ""}`}>
          <span className="tool-state-light" />
          <div>
            <div className="tool-big">{d.patternName ?? "–"}</div>
            <div className="tool-sub">{d.playing ? "Playing" : "Stopped"}</div>
          </div>
        </div>
        <div className="bpm">
          <span>{d.bpm ?? "–"}</span> BPM
        </div>
      </div>
      <div className="drum-controls">
        <button className="button button-primary" disabled={!editable} onClick={() => send({ type: "setDrum", playing: !d.playing })}>
          {d.playing ? <StopIcon size={15} weight="fill" /> : <PlayIcon size={15} weight="fill" />}
          {d.playing ? "Stop" : "Play"}
        </button>
        <Slider label="Level" value={d.level} disabled={!editable} format={num} onChange={(v) => send({ type: "setDrum", level: v })} />
      </div>
      {styles.length > 0 && (
        <div className="patterns">
          <div className="pattern-styles" role="group" aria-label="Styles">
            {styles.map(([name], i) => (
              <button key={name} aria-pressed={i === style} onClick={() => setStyle(i)}>
                {name}
              </button>
            ))}
          </div>
          <div className="pattern-grid">
            {patterns.map(([v, name]) => (
              <button key={v} className="pattern" aria-pressed={v === d.pattern} disabled={!editable} onClick={() => send({ type: "setDrum", pattern: v })}>
                {name}
              </button>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}

const TITLES: Record<Tool, string> = { tuner: "Tuner", looper: "Looper", drums: "Drums" };

/** Open a tool from the app: like the official app, this also brings it up on the pedal. */
export function showTool(tool: Tool, editable: boolean) {
  openTool(tool);
  if (!editable) return;
  if (tool === "tuner") send({ type: "setTuner", on: true });
  else send({ type: "showPage", module: tool === "looper" ? LOOP : DRUM });
}

/** Opens and closes the popups as the pedal brings the tools up, and shows the open one. */
/** Why the tool's controls are greyed out, once at its top (a replay, Listen Only, no pedal). */
export function ReadOnlyNote() {
  const editable = useEditable();
  const reason = useReadOnlyReason();
  if (editable) return null;
  return <Message tone="dim">{reason ? `${reason.replace(/…$/, "")}.` : "Connect your pedal to use this."}</Message>;
}

export default function ToolPopup() {
  const tool = useUi((s) => s.tool);
  const tunerOn = useStore((s) => s.sections.extras?.tuner.active);
  const page = useStore((s) => s.sections.live?.page);
  const editable = useEditable();
  // the values last seen, so only a change on the pedal opens or closes a popup (not the state at connect)
  const seen = useRef({ tunerOn, page });

  useEffect(() => {
    const before = seen.current.tunerOn;
    seen.current.tunerOn = tunerOn;
    if (before == null || tunerOn == null || before === tunerOn) return;
    if (tunerOn) openTool("tuner");
    else closeTool("tuner");
  }, [tunerOn]);

  useEffect(() => {
    const before = seen.current.page;
    seen.current.page = page;
    if (before === undefined || page === undefined || before === page) return;
    if (page === LOOP) openTool("looper");
    else if (page === DRUM) openTool("drums");
    else {
      closeTool("looper");
      closeTool("drums");
    }
  }, [page]);

  if (!tool) return null;

  // closing the tuner turns it off on the pedal too, as leaving it there does
  const close = () => {
    if (tool === "tuner" && editable && tunerOn) send({ type: "setTuner", on: false });
    closeTool(tool);
  };

  return (
    <Modal title={TITLES[tool]} onClose={close} className={`tool-popup tool-popup-${tool}`}>
      <ReadOnlyNote />
      {tool === "tuner" ? <Tuner /> : tool === "looper" ? <Looper /> : <Drums />}
    </Modal>
  );
}
