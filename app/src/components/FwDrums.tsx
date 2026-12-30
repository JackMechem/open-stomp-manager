// The pedal's drum machine with the custom firmware (v51): the top bar's Drums button and its popup, like the stock
// firmware's Drums tool: start / stop (status `drums=`), the pattern, tempo with tap, and level. The same settings
// (dr_pat, dr_bpm, dr_level) are in Pedal Settings > Drums, with the rest of the drums' options.

import { PlayIcon, StopIcon } from "@phosphor-icons/react";
import { useRef, useState } from "react";
import { fwJob, fwSet, setFwUi, useFw, useFwStatus, useFwUi } from "../fw";
import { DRUM_PATTERNS } from "../fwParams";
import { Modal } from "./Modal";
import Slider from "./Slider";
import DrumIcon from "./DrumIcon";
import "./Tools.css";
import { useLegacyLayout } from "./SideContent";

const BPM_MIN = 40;
const BPM_MAX = 240;
const LEVEL_MIN = -24;
const LEVEL_MAX = 6;

/** Tap tempo (issue #12): the average of the last few taps' gaps, sent as the Tempo setting. A pause of over 2 s
 * starts a new count. Returns the tap handler and the tempo the taps gave (null before the second tap). */
export function useTapTempo() {
  const taps = useRef<number[]>([]);
  const [shown, setShown] = useState<number | null>(null);
  const tap = () => {
    const now = performance.now();
    const t = taps.current;
    if (t.length && now - t[t.length - 1] > 2000) t.length = 0;
    t.push(now);
    if (t.length > 5) t.shift();
    if (t.length < 2) return setShown(null);
    const bpm = Math.round(60000 / ((t[t.length - 1] - t[0]) / (t.length - 1)));
    const clamped = Math.min(BPM_MAX, Math.max(BPM_MIN, bpm));
    setShown(clamped);
    fwSet("dr_bpm", clamped);
  };
  return { tap, shown };
}

/** Whether the pedal has the drums (firmware v51: their settings and `drums=` in the status). */
const useHasDrums = () => {
  const settings = useFw((s) => "dr_pat" in s.settings);
  const status = useFwStatus().drums != null;
  return settings && status;
};

/** The top bar's Drums button: opens the popup; its light says they're playing. */
export function FwDrumsButton() {
  const legacy = useLegacyLayout();
  const open = useFwUi((s) => s.drums);
  const playing = useFwStatus().drums === "1";
  if (!useHasDrums()) return null;
  return (
    <button className={`tool-button ${playing ? "tool-button-on" : ""}`} aria-pressed={open} title={legacy ? "The pedal's drum machine" : undefined} onClick={() => setFwUi({ drums: !open })}>
      <DrumIcon size={17} />
      <span className="tool-label">Drums</span>
      {playing && <span className="tool-button-light" aria-label="playing" />}
    </button>
  );
}

/** The Drums popup. Closing it leaves the drums as they are (they keep playing). */
export function FwDrumsPopup() {
  const open = useFwUi((s) => s.drums);
  const has = useHasDrums();
  const playing = useFwStatus().drums === "1";
  const busy = useFw((s) => s.busy != null);
  const pattern = useFw((s) => s.settings.dr_pat ?? null);
  const bpm = useFw((s) => s.settings.dr_bpm ?? null);
  const level = useFw((s) => s.settings.dr_level ?? null);
  const { tap, shown } = useTapTempo();
  if (!open || !has) return null;
  const p = pattern == null ? null : Math.round(pattern);
  return (
    <Modal title="Drums" onClose={() => setFwUi({ drums: false })} className="tool-popup">
      <div className="tool">
        <div className="drum-top">
          <div className={`tool-state ${playing ? "tool-state-play" : ""}`}>
            <span className="tool-state-light" />
            <div>
              <div className="tool-big">{p != null ? (DRUM_PATTERNS[p] ?? `Pattern ${p + 1}`) : "–"}</div>
              <div className="tool-sub">{playing ? "Playing" : "Stopped"}</div>
            </div>
          </div>
          <div className="bpm">
            <span>{shown ?? (bpm != null ? Math.round(bpm) : "–")}</span> BPM
          </div>
        </div>
        <div className="drum-controls">
          <button className="button button-primary" disabled={busy} onClick={() => fwJob({ type: "drums", on: !playing })}>
            {playing ? <StopIcon size={15} weight="fill" /> : <PlayIcon size={15} weight="fill" />}
            {playing ? "Stop" : "Play"}
          </button>
          <Slider
            label="Level"
            value={level == null ? null : Math.round(level) - LEVEL_MIN}
            max={LEVEL_MAX - LEVEL_MIN}
            format={(v) => `${v + LEVEL_MIN > 0 ? "+" : ""}${v + LEVEL_MIN} dB`}
            disabled={busy}
            onChange={(v) => fwSet("dr_level", v + LEVEL_MIN)}
          />
        </div>
        <div className="drum-controls">
          <Slider
            label="Tempo"
            value={bpm == null ? null : Math.round(bpm) - BPM_MIN}
            max={BPM_MAX - BPM_MIN}
            format={(v) => `${v + BPM_MIN} BPM`}
            disabled={busy}
            onChange={(v) => fwSet("dr_bpm", v + BPM_MIN)}
          />
          <button className="button" disabled={busy} title="Click in time, at least twice" onClick={tap}>
            Tap
          </button>
        </div>
        <div className="patterns">
          <div className="pattern-grid" role="group" aria-label="Pattern">
            {DRUM_PATTERNS.map((name, i) => (
              <button key={name} className="pattern" aria-pressed={i === p} disabled={busy} onClick={() => fwSet("dr_pat", i)}>
                {name}
              </button>
            ))}
          </div>
        </div>
      </div>
    </Modal>
  );
}
