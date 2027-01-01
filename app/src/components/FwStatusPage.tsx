import { ArrowCounterClockwiseIcon } from "@phosphor-icons/react";
// Custom firmware: what the pedal reports (its Settings > Info, from the status line), the remote (its
// knob, buttons and footswitches), the display-speed diagnostics (v35) and a console for the text protocol. Pedal data
// backups (FwData.tsx) come first, above the pedal's info.

import { useEffect, useRef, useState } from "react";
import { fwJob, fwSet, num, setFwUi, useFw, useFwStatus, useFwUi } from "../fw";
import BackLink from "./BackLink";
import { PAGE_NAME } from "./CustomFirmware";
import { BLE_STATES, LOOP_STATES, loopSeconds, PERF_SETTINGS } from "../fwParams";
import { FwSettingRow } from "./FwControls";
import FwCrashes from "./FwCrashes";
import FwLoader from "./FwLoader";
import { PedalData } from "./FwData";
import "./Settings.css";

type Tone = "good" | "warn" | "dim" | "usb" | "";

function Info({ label, value, tone = "" }: { label: string; value: string; tone?: Tone }) {
  return (
    <div className="info-row">
      <span>{label}</span>
      <span className={tone === "dim" ? "faint" : tone ? `fw-tone-${tone}` : ""}>{value || "–"}</span>
    </div>
  );
}

export function uptime(t: number | null) {
  if (t == null) return "";
  const s = Math.floor(t);
  return `${Math.floor(s / 3600)}:${String(Math.floor(s / 60) % 60).padStart(2, "0")}:${String(s % 60).padStart(2, "0")}`;
}

/** The pedal's Info page, as far as the status line tells, and its firmware version (the `version` reply, build 63 on). */
export function InfoRows() {
  const f = useFwStatus();
  const port = useFw((s) => s.port);
  const transport = useFw((s) => s.transport);
  const presets = useFw((s) => s.presets);
  const version = useFw((s) => s.version);
  const bat = f.bat;
  const mv = num(f, "bat_mv");
  const charging = f.charging === "1";
  const paused = f.paused === "1";
  const rec = f.ua_rec === "1";
  const play = f.ua_play === "1";
  const dsp = num(f, "dsp");
  const max = num(f, "max");
  const ovl = num(f, "ovl") ?? 0;
  const input = f.in;
  const name = (k: "nam" | "ir") => (f[k] == null ? "" : f[k] === "none" ? "None" : f[k] === "LOADFAIL" ? "Didn't load" : f[k].replace(/_/g, " "));
  return (
    <div className="fw-info">
      <Info label="Connected on" value={port == null ? "" : transport === "bluetooth" ? `Bluetooth: ${port.replace(/ \(Bluetooth\)$/, "")}` : `USB: ${port}`} />
      <Info label="Firmware" value={version?.replace(/ model=\d+$/, "") ?? ""} />
      <Info label="Uptime" value={uptime(num(f, "t"))} />
      <Info
        label="Battery"
        value={bat == null ? "" : bat === "?" ? "Measuring…" : `${bat}%${mv ? ` · ${(mv / 1000).toFixed(2)} V` : ""}`}
        tone={bat === "?" ? "dim" : Number(bat) <= 10 && !charging ? "warn" : ""}
      />
      <Info label="Charging" value={f.charging == null ? "" : charging ? "Yes" : paused ? "Paused (computer)" : "No"} tone={charging ? "good" : paused ? "warn" : "dim"} />
      <Info label="USB power" value={f.vbus == null ? "" : f.vbus === "1" ? "Yes" : "No"} tone={f.vbus === "1" ? "" : "dim"} />
      <Info label="Computer" value={f.host == null ? "" : f.host === "1" ? "Connected" : "Not connected"} tone={f.host === "1" ? "good" : "dim"} />
      <Info label="USB audio" value={f.ua_rec == null ? "" : rec && play ? "Recording + playing" : rec ? "Recording" : play ? "Playing" : "Idle"} tone={rec || play ? "usb" : "dim"} />
      <Info label="DSP load" value={dsp == null ? "" : `${Math.round(dsp)}% (peak ${Math.round(max ?? 0)}%)`} tone={(max ?? 0) >= 90 ? "warn" : ""} />
      <Info label="Overloads" value={f.ovl ?? ""} tone={ovl ? "warn" : "dim"} />
      <Info label="Input peak" value={input == null ? "" : input === "-inf" ? "Silent" : `${parseFloat(input).toFixed(1)} dB`} tone={input && input !== "-inf" && parseFloat(input) > -1 ? "warn" : ""} />
      <Info label="Presets saved" value={presets.length ? `${presets.filter(Boolean).length} of ${presets.length}` : ""} />
      <Info label="Amp model" value={name("nam")} tone={f.nam === "LOADFAIL" ? "warn" : ""} />
      <Info label="Cab IR" value={name("ir")} tone={f.ir === "LOADFAIL" ? "warn" : ""} />
      {f.loop != null && (
        <Info
          label="Looper"
          value={`${LOOP_STATES[f.loop] ?? f.loop}${f.loop === "empty" ? "" : ` · ${loopSeconds(num(f, "loop_pos_ms"))} of ${loopSeconds(num(f, "loop_len_ms"))}`}`}
          tone={f.loop === "empty" ? "dim" : f.loop === "rec" || f.loop === "dub" ? "warn" : ""}
        />
      )}
      {f.ble != null && (
        <Info
          label="Bluetooth"
          value={`${BLE_STATES[f.ble] ?? f.ble}${num(f, "ble_err") ? `   ${f.ble_err} errors` : ""}${num(f, "ble_resent") ? `   ${f.ble_resent} resent` : ""}${num(f, "ble_lost") ? `   ${f.ble_lost} lost` : ""}`}
          tone={num(f, "ble_err") || num(f, "ble_lost") ? "warn" : f.ble === "linked" ? "good" : f.ble === "off" ? "dim" : ""}
        />
      )}
      {f.adc === "CALFAIL" && <Info label="Input converter" value="Calibration failed" tone="warn" />}
      {f.mem === "ERR" && <Info label="Memory settings" value="Not applied (error)" tone="warn" />}
      {f.fb === "0" && <Info label="Screen buffer" value="Unavailable" tone="warn" />}
    </div>
  );
}

export const REMOTE: { action: string; label: string; title: string }[] = [
  { action: "ccw", label: "◀ Turn", title: "Turn the edit knob left" },
  { action: "press", label: "Press", title: "Press the edit knob" },
  { action: "cw", label: "Turn ▶", title: "Turn the edit knob right" },
  { action: "back", label: "Back", title: "The Back button" },
  { action: "hold", label: "Hold", title: "Hold the edit knob (move a block on Home)" },
  { action: "sys", label: "System", title: "The System (Settings) button" },
  { action: "savebtn", label: "Save", title: "The Save button" },
  { action: "geqbtn", label: "EQ", title: "The Global EQ button" },
  { action: "fsl", label: "Left Switch", title: "Press the left footswitch" },
  { action: "fsr", label: "Right Switch", title: "Press the right footswitch" },
  { action: "fsboth", label: "Tap Both", title: "Tap both footswitches (Settings › Footswitches › Tap both: the next mode by default)" },
  { action: "fshold", label: "Hold Both", title: "Hold both footswitches (Settings › Footswitches › Hold both: the tuner by default)" },
];

function Remote() {
  const f = useFwStatus();
  const busy = useFw((s) => s.busy != null);
  return (
    <section className="settings-group">
      <div className="settings-group-head">
        <h3>Remote</h3>
        <p>
          Works the pedal's controls from here. Its screen now: <b>{f.ui ?? "—"}</b>
        </p>
      </div>
      <div className="fw-remote">
        {REMOTE.map((r) => (
          <button key={r.action} className="button button-small" title={r.title} disabled={busy} onClick={() => fwJob({ type: "ui", action: r.action, count: null })}>
            {r.label}
          </button>
        ))}
      </div>
    </section>
  );
}

const TIMINGS: [string, string][] = [
  ["ui_ms_max", "Screen update (max)"],
  ["pass_ms_max", "Main loop pass (max)"],
  ["dma_ms_max", "Panel DMA send (max)"],
  ["cpu_send_ms_max", "Panel CPU send (max)"],
  ["draw_wait_ms_max", "Drawing waits for a send (max)"],
  ["px_dma", "Pixels by DMA"],
  ["px_cpu", "Pixels by CPU"],
  ["draw_waits", "Drawing waits for a send"],
];
const COUNTERS: [string, string][] = [
  ["late", "Late audio blocks"],
  ["starve", "Starved"],
  ["err", "Audio errors"],
  ["rate", "Sample rate"],
  ["ua_fifo", "USB playback FIFO"],
  ["ua_under", "USB underruns"],
  ["ua_blocks", "USB blocks (rec/play)"],
  ["ua_db", "USB levels dB (rec/play)"],
  ["enc", "Encoder raw"],
  ["knob", "Level knob raw"],
  ["bat_adc", "Battery ADC"],
  ["bat_now", "Battery now %"],
  ["gpio2_20", "Charger pin"],
];

function Diagnostics() {
  const f = useFwStatus();
  const settings = useFw((s) => s.settings);
  const perf = useFw((s) => s.perf);
  const bench = useFw((s) => s.bench);
  const busy = useFw((s) => s.busy != null);
  const [steps, setSteps] = useState(20);
  // the status line's maxima reset every report: keep the worst seen while this page is open
  const [worst, setWorst] = useState<Record<string, number>>({});
  useEffect(() => {
    setWorst((w) => {
      let changed = false;
      const next = { ...w };
      for (const [k] of TIMINGS.filter(([k]) => k.endsWith("_ms_max"))) {
        const v = num(f, k);
        if (v != null && v > (next[k] ?? -1)) {
          next[k] = v;
          changed = true;
        }
      }
      return changed ? next : w;
    });
  }, [f]);
  return (
    <section className="settings-group">
      <div className="settings-group-head">
        <h3>Display Speed (Advanced)</h3>
        <p>How the screen is drawn and sent. These are saved like settings but aren't on the pedal's Settings page.</p>
      </div>
      {PERF_SETTINGS.map((s) => (
        <FwSettingRow key={s.key} param={s} value={s.key in settings ? settings[s.key] : null} disabled={busy || !(s.key in settings)} onChange={(v) => fwSet(s.key, v)} />
      ))}
      <Info label="In use" value={[...["fb_mem", "dly_mem", "lcd_dma", "lcd_diff"], ...["lcd_whole", "dcache"].filter((k) => k in f)].map((k) => `${k}=${f[k] ?? "?"}`).join("  ")} />
      {TIMINGS.map(([k, label]) => (
        <Info key={k} label={label} value={f[k] == null ? "" : `${f[k]}${k.endsWith("_ms_max") ? ` ms (worst ${worst[k] ?? "–"})` : ""}`} />
      ))}
      <div className="settings-buttons">
        <button className="button button-small" disabled={busy} onClick={() => fwJob({ type: "perf" })}>
          Read Perf
        </button>
        <label className="fw-inline">
          Bench steps
          <input type="number" min={2} max={200} value={steps} onChange={(e) => setSteps(Math.max(2, Math.min(200, Number(e.target.value) || 2)))} />
        </label>
        <button className="button button-small" disabled={busy} title="Turns the edit knob on the screen shown, back and forth, timing each redraw" onClick={() => fwJob({ type: "bench", steps })}>
          Run Bench
        </button>
        <button className="button button-small button-quiet" onClick={() => setWorst({})}>
          <ArrowCounterClockwiseIcon size={14} /> Clear Worst
        </button>
      </div>
      {perf && <pre className="fw-pre">{perf}</pre>}
      {bench && <pre className="fw-pre">{bench}</pre>}
      <div className="settings-group-head fw-subhead">
        <h3>Counters</h3>
      </div>
      {COUNTERS.map(([k, label]) => (
        <Info key={k} label={label} value={f[k] ?? ""} />
      ))}
    </section>
  );
}

function Console() {
  const lines = useFw((s) => s.console);
  const connected = useFw((s) => s.connected);
  const [text, setText] = useState("");
  const [history, setHistory] = useState<string[]>([]);
  const [at, setAt] = useState(-1);
  const end = useRef<HTMLDivElement>(null);
  useEffect(() => {
    // (the console alone: scrollIntoView moved the page down to it as well, whenever the page opened)
    const box = end.current?.parentElement;
    if (box) box.scrollTop = box.scrollHeight;
  }, [lines.length]);
  return (
    <section className="settings-group">
      <div className="settings-group-head">
        <h3>Console</h3>
        <p>
          Sends a line of the pedal's text protocol (<code>help</code> lists it). Replies show here; the status line doesn't.
        </p>
      </div>
      <div className="fw-console">
        {lines.map((l, i) => (
          <div key={i} className={l.sent ? "fw-console-sent" : ""}>
            {l.sent ? "> " : ""}
            {l.text}
          </div>
        ))}
        <div ref={end} />
      </div>
      <form
        className="fw-console-input"
        onSubmit={(e) => {
          e.preventDefault();
          const line = text.trim();
          if (!line) return;
          fwJob({ type: "console", line });
          setHistory((h) => [line, ...h.filter((x) => x !== line)].slice(0, 50));
          setAt(-1);
          setText("");
        }}
      >
        <input
          value={text}
          maxLength={95}
          spellCheck={false}
          aria-label="Console command"
          placeholder={connected ? "help" : "Not connected"}
          disabled={!connected}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key !== "ArrowUp" && e.key !== "ArrowDown") return;
            e.preventDefault();
            const n = Math.max(-1, Math.min(history.length - 1, at + (e.key === "ArrowUp" ? 1 : -1)));
            setAt(n);
            setText(n < 0 ? "" : history[n]);
          }}
        />
        <button className="button button-small" type="submit" disabled={!connected || !text.trim()}>
          Send
        </button>
      </form>
    </section>
  );
}

export default function FwStatusPage() {
  const back = useFwUi((u) => u.back);
  return (
    <div className="fw-page fw-status-page">
      <BackLink label={`Back to ${PAGE_NAME[back]}`} onClick={() => setFwUi({ tab: back })} />
      <header className="fw-head">
        <div>
          <h2 className="fw-title">Status & Backup</h2>
          <p className="fw-sub">The pedal's details, its backups, and timings and a console for troubleshooting.</p>
        </div>
      </header>
      <section className="settings-group">
        <div className="settings-group-head">
          <h3>Pedal</h3>
        </div>
        <InfoRows />
      </section>
      <PedalData />
      <FwCrashes />
      <FwLoader />
      <Remote />
      <Diagnostics />
      <Console />
    </div>
  );
}
