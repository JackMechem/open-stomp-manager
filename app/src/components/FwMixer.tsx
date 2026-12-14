// Custom firmware, build 92: the Mixer. The levels side by side as faders: this preset's own volume (saved with the
// preset), then the guitar, playback, the looper and the drums (pedal settings). The master knob stays the volume of
// everything. With Level meters on, a meter beside each fader (the status line's lv=).

import { useRef, type ReactNode } from "react";
import { useLiveValue, useWheel } from "../controls";
import { fwSet, num, setFwUi, useFw, useFwStatus } from "../fw";
import { Modal } from "./Modal";
import { formatValue, fromPosition, MIXER_SETTINGS, positions, PRESET_VOLUME, SETTING_DEFAULTS, toPosition, type FwParam } from "../fwParams";
import { meterFrac, meterText, meterZone, parseLv, usePeakHold, type Levels } from "../fwLevels";
import { FwSwitch } from "./FwControls";
import "./FwMixer.css";

/** A level bar, bottom-up (vertical) or left to right, with an optional peak-hold tick. */
export function LevelMeter({ db, peak, dim, horizontal, title }: { db: number | null; peak?: number | null; dim?: boolean; horizontal?: boolean; title?: string }) {
  const f = db == null ? 0 : meterFrac(db);
  const cut = `${((1 - f) * 100).toFixed(1)}%`;
  return (
    <span className={`lvl ${horizontal ? "lvl-h" : "lvl-v"} ${dim ? "lvl-dim" : ""}`} title={title}>
      <span className="lvl-fill" style={{ clipPath: horizontal ? `inset(0 ${cut} 0 0)` : `inset(${cut} 0 0 0)` }} />
      {peak != null && peak > -48 && (
        <span className={`lvl-peak lvl-${meterZone(peak)}`} style={horizontal ? { left: `${meterFrac(peak) * 100}%` } : { bottom: `${meterFrac(peak) * 100}%` }} />
      )}
    </span>
  );
}

/** A meter beside a fader: the level, its peak held a second. */
function StripMeter({ db }: { db: number | null }) {
  const peak = usePeakHold(db);
  return <LevelMeter db={db} peak={peak} title={meterText(db)} />;
}

/**
 * A vertical fader: drag its cap (or click the groove to jump there), scroll, or the arrow keys (Page Up / Down: bigger
 * steps, Home / End: the ends); a double-click puts it back to `home`. Like the app's slider, it shows its own value
 * while in use and sends at most one change per frame.
 */
function Fader({ param, value, home, disabled, onChange }: { param: FwParam; value: number | null; home: number; disabled: boolean; onChange: (v: number) => void }) {
  const n = positions(param);
  // (the live value is a fader position; the pedal gets the parameter's value for it)
  const { local, change: show, release } = useLiveValue((p) => onChange(fromPosition(param, p)));
  const track = useRef<HTMLDivElement>(null);
  const drag = useRef<{ y: number; pos: number } | null>(null);

  const off = disabled || value == null;
  const pos = local ?? (value == null ? null : toPosition(param, value));
  const change = (p: number) => {
    p = Math.max(0, Math.min(n, Math.round(p)));
    if (p !== pos) show(p);
  };
  const at = (clientY: number) => {
    const r = track.current!.getBoundingClientRect();
    return ((r.bottom - clientY) / r.height) * n;
  };

  // scrolling moves the fader instead of the page
  useWheel(track, (e) => {
    if (off || pos == null) return;
    e.preventDefault();
    change(pos + (e.deltaY < 0 ? 1 : -1));
    release();
  });

  const frac = pos == null ? 0 : pos / n;
  const homeFrac = toPosition(param, home) / n;
  const big = Math.max(1, Math.round(n / 8));
  const text = pos == null ? "—" : formatValue(param, fromPosition(param, pos));
  return (
    <div className={`mix-fader ${off ? "mix-fader-off" : ""} ${local != null ? "mix-fader-active" : ""}`}>
      <div
        ref={track}
        className="mix-track"
        role="slider"
        tabIndex={off ? -1 : 0}
        aria-label={param.label}
        aria-orientation="vertical"
        aria-valuemin={0}
        aria-valuemax={n}
        aria-valuenow={pos ?? undefined}
        aria-valuetext={text}
        aria-disabled={off || undefined}
        title={off ? undefined : `Double-click: back to ${formatValue(param, home)}`}
        onPointerDown={(e) => {
          if (off || pos == null || e.button !== 0) return;
          e.currentTarget.setPointerCapture(e.pointerId);
          // on the cap: move it from where it is; elsewhere: jump there first
          const onCap = (e.target as HTMLElement).classList.contains("mix-cap");
          if (!onCap) change(at(e.clientY));
          drag.current = { y: e.clientY, pos: onCap ? pos : Math.max(0, Math.min(n, Math.round(at(e.clientY)))) };
        }}
        onPointerMove={(e) => {
          const d = drag.current;
          if (!d) return;
          const h = track.current!.getBoundingClientRect().height;
          change(d.pos + ((d.y - e.clientY) / h) * n);
        }}
        onPointerUp={() => {
          if (drag.current) release();
          drag.current = null;
        }}
        onDoubleClick={() => {
          if (off) return;
          change(toPosition(param, home));
          release();
        }}
        onKeyDown={(e) => {
          if (off || pos == null) return;
          const step = { ArrowUp: 1, ArrowRight: 1, ArrowDown: -1, ArrowLeft: -1, PageUp: big, PageDown: -big }[e.key];
          const to = step != null ? pos + step : e.key === "Home" ? 0 : e.key === "End" ? n : null;
          if (to == null) return;
          e.preventDefault();
          change(to);
          release();
        }}
      >
        <span className="mix-groove" />
        {!off && <span className="mix-fill" style={{ height: `${frac * 100}%` }} />}
        <span className="mix-home" style={{ bottom: `${homeFrac * 100}%` }} title="The default level (double-click the fader to go back to it)" />
        {!off && <span className="mix-cap" style={{ bottom: `${frac * 100}%` }} />}
      </div>
      <span className="mix-value">{text}</span>
    </div>
  );
}

interface Channel {
  param: FwParam;
  /** Which of lv= its meter shows. */
  meter: keyof Levels;
}

const CHANNELS: Channel[] = [
  { param: MIXER_SETTINGS[0], meter: "out" },
  { param: MIXER_SETTINGS[1], meter: "play" },
  { param: MIXER_SETTINGS[2], meter: "loop" },
  { param: MIXER_SETTINGS[3], meter: "drums" },
];
const METERS = MIXER_SETTINGS[4];
/** What a channel is, under its name where the name alone doesn't say (Playback: in % where the others are in dB). */
const SUB: Record<string, string> = { [MIXER_SETTINGS[0].key]: "The pedal's sound", [MIXER_SETTINGS[1].key]: "USB audio", [MIXER_SETTINGS[2].key]: "Loop playback", [MIXER_SETTINGS[3].key]: "Beat and click" };

function Strip({ label, sub, children, note }: { label: string; sub?: string; children: ReactNode; note?: string }) {
  return (
    <div className="mix-strip">
      <div className="mix-head">
        <span className="mix-name">{label}</span>
        {sub != null && <span className="mix-sub">{sub}</span>}
      </div>
      <div className="mix-body">{children}</div>
      {note && <p className="mix-note">{note}</p>}
    </div>
  );
}

/** The Mixer: a popup from the top bar's Mixer button, over whichever page is open. */
export function FwMixerPopup() {
  return (
    <Modal title="Mixer" onClose={() => setFwUi({ mixer: false })} className="mix-popup">
      <FwMixer />
    </Modal>
  );
}

function FwMixer() {
  const f = useFwStatus();
  const settings = useFw((s) => s.settings);
  const presets = useFw((s) => s.presets);
  const busy = useFw((s) => s.busy != null);
  const metersOn = (settings[METERS.key] ?? 0) > 0.5;
  const lv = metersOn ? parseLv(f.lv) : null;
  const preset = num(f, "preset") ?? 0;
  const presetName = preset > 0 ? presets[preset - 1] : null;
  const pvol = num(f, PRESET_VOLUME.key);
  const meter = (k: keyof Levels) => (metersOn ? <StripMeter db={lv ? lv[k] : null} /> : null);
  return (
    <div className="fw-mixer">
      <header className="mix-top">
        <p className="fw-sub">The level of everything the pedal plays. The pedal's master knob scales them all.</p>
        {METERS.key in settings && (
          <div className="mix-meters-switch" title="Level bars here, on the Sound page's blocks and on the pedal's screen (Settings › Display › Level meters)">
            <FwSwitch label="Level meters" on={metersOn} disabled={busy} onChange={(on) => fwSet(METERS.key, on ? 1 : 0)} />
          </div>
        )}
      </header>
      <div className="mix-board">
        {metersOn && (
          <section className="mix-group" aria-labelledby="mix-h-input">
            <h3 className="mix-caption" id="mix-h-input">Input</h3>
            <div className="mix-strips">
              <Strip label="Input" sub={meterText(lv ? lv.in : null) || "…"}>
                {meter("in")}
              </Strip>
            </div>
          </section>
        )}
        <section className="mix-group" aria-labelledby="mix-h-preset">
          <h3 className="mix-caption" id="mix-h-preset">This Preset</h3>
          <div className="mix-strips">
            <Strip
              label="Level"
              sub={preset > 0 ? `P${String(preset).padStart(2, "0")} ${presetName ?? "…"}` : "No preset"}
              note={preset > 0 ? undefined : "Load a preset to set its volume."}
            >
              <Fader param={PRESET_VOLUME} value={pvol} home={PRESET_VOLUME.def ?? 0} disabled={busy || preset <= 0} onChange={(v) => fwSet(PRESET_VOLUME.key, v)} />
              {meter("out")}
            </Strip>
          </div>
        </section>
        <section className="mix-group" aria-labelledby="mix-h-every">
          <h3 className="mix-caption" id="mix-h-every">Every Preset</h3>
          <div className="mix-strips">
            {CHANNELS.map(({ param, meter: m }) => (
              <Strip key={param.key} label={param.label} sub={SUB[param.key]}>
                <Fader
                  param={param}
                  value={param.key in settings ? settings[param.key] : null}
                  home={SETTING_DEFAULTS[param.key] ?? 0}
                  disabled={busy}
                  onChange={(v) => fwSet(param.key, v)}
                />
                {meter(m)}
              </Strip>
            ))}
          </div>
        </section>
      </div>
      {metersOn && !lv && <p className="fw-note">Waiting for the pedal's levels…</p>}
    </div>
  );
}
