// The pedal's DSP load: in the top bar a small bar in the blocks' colours, a larger one with their names when pointed
// at, and a popup with each block, the last minute, memory and the audio's health. All of it from the status line (and
// the `mods` reply): nothing here changes the pedal.

import { WarningIcon } from "@phosphor-icons/react";
import { useEffect, useRef, useState, type PointerEvent } from "react";
import { createPortal } from "react-dom";
import { addDspSample, DSP_SPAN_MS, dspHistory } from "../dspHistory";
import { useSteadyName } from "../announce";
import { chainOrder, fwJob, num, setFwUi, useFw, useFwStatus, useFwUi } from "../fw";
import { blockDspText, parseBlockDsp } from "../fwLevels";
import { INSTANCES, instBlock, instNames, type InstId } from "../fwParams";
import { noLimit } from "../fwSlots";
import { parseMods, size } from "../fwStorage";
import { goToPage } from "./CustomFirmware";
import { STORAGE_PAGE } from "./FwSettings";
import { summary } from "./FwSound";
import { uptime } from "./FwStatusPage";
import { Modal } from "./Modal";
import "./FwDsp.css";

/** The Overload guard's limits (`ovl_limit`, build 101). */
const LIMITS = [80, 85, 88, 90, 92, 95];
const clamp = (n: number) => Math.max(0, Math.min(100, n));

interface Share {
  id: InstId;
  name: string;
  module: string;
  pct: number;
}

/** The load by block, in the chain's order. `rest`: the pedal's own work (the total less the blocks). `shares` null: firmware before
 * build 185, which only tells the total. */
function useDsp() {
  const f = useFwStatus();
  const dsp = num(f, "dsp") ?? 0;
  const by = parseBlockDsp(f.bdsp);
  const order = chainOrder(f);
  const names = instNames(order);
  const shares: Share[] | null =
    by && order.map((id) => ({ id, name: names[id], module: instBlock(id).module, pct: by.get(INSTANCES.indexOf(id)) ?? 0 })).filter((s) => s.pct > 0);
  // (the blocks' are means over half a second and the total is of now: never less than nothing)
  const rest = shares ? Math.max(0, dsp - shares.reduce((a, s) => a + s.pct, 0)) : dsp;
  return { f, dsp, peak: Math.max(dsp, num(f, "max") ?? 0), shares, rest };
}

function Bar({ shares, rest, limit }: { shares: Share[] | null; rest: number; limit?: number | null }) {
  return (
    <span className="dsp-bar" aria-hidden>
      {shares?.map((s) => <span key={s.id} data-module={s.module} style={{ width: `${clamp(s.pct)}%` }} />)}
      {rest > 0 && <span className={shares ? "dsp-rest" : "dsp-total"} style={{ width: `${clamp(rest)}%` }} />}
      {limit != null && <i className="dsp-limit" style={{ left: `${limit}%` }} />}
    </span>
  );
}

function Row({ module, name, note, pct }: { module?: string; name: string; note?: string; pct: number }) {
  return (
    <>
      <span className={`dsp-dot ${module ? "" : "dsp-dot-rest"}`} data-module={module} aria-hidden />
      <span className="dsp-name">
        {name}
        {note && note !== "—" && <span className="dsp-note">{note}</span>}
      </span>
      <span className="dsp-pct">{blockDspText(pct)}</span>
    </>
  );
}

/** A block in the popup: opens it on the Sound page. */
function BlockButton({ share: s, note }: { share: Share; note: string }) {
  const name = useSteadyName(`${s.name}${note && note !== "—" ? `, ${note}` : ""}, ${blockDspText(s.pct)}`);
  return (
    <button
      {...name}
      title={`Open ${s.name} on the Sound page`}
      onClick={() => {
        setFwUi({ dsp: false, block: s.id });
        goToPage("sound");
      }}
    >
      <Row module={s.module} name={s.name} note={note} pct={s.pct} />
    </button>
  );
}

/** The top bar's readout. `near`: the peak load has stayed near the limit. */
export function FwDspButton({ near }: { near: boolean }) {
  const { f, dsp, peak, shares, rest } = useDsp();
  const open = useFwUi((s) => s.dsp);
  const button = useRef<HTMLButtonElement>(null);
  const [at, setAt] = useState<{ top: number; left: number } | null>(null);
  const name = useSteadyName(`DSP ${Math.round(dsp)}%${near ? ", near the limit" : ""}`);
  const t = num(f, "t");
  useEffect(() => {
    if (t != null) addDspSample(t, dsp, peak);
  }, [t, dsp, peak]);
  const show = () => {
    const r = button.current?.getBoundingClientRect();
    if (r) setAt({ top: r.bottom + 6, left: Math.max(8, Math.min(window.innerWidth - 288, r.left + r.width / 2 - 140)) });
  };
  const hide = () => setAt(null);
  return (
    <>
      <button
        ref={button}
        className={`dsp-button ${dsp >= 90 || near ? "dsp-warn" : ""}`}
        aria-haspopup="dialog"
        aria-expanded={open}
        aria-label={name["aria-label"]}
        onPointerEnter={(e) => e.pointerType === "mouse" && show()}
        onPointerLeave={hide}
        onFocus={(e) => {
          name.onFocus();
          if (e.currentTarget.matches(":focus-visible")) show();
        }}
        onBlur={() => {
          name.onBlur();
          hide();
        }}
        onKeyDown={(e) => e.key === "Escape" && hide()}
        onClick={() => {
          hide();
          setFwUi({ dsp: !open });
        }}
      >
        {near && <WarningIcon size={14} weight="fill" aria-hidden />}
        <span className="dsp-label">DSP</span>
        <Bar shares={shares} rest={rest} />
        <b>{Math.round(dsp)}%</b>
      </button>
      {at &&
        !open &&
        createPortal(
          <div className="dsp-flyout" style={at} aria-hidden>
            <div className="dsp-flyout-head">
              <span>DSP Load</span>
              <b>{Math.round(dsp)}%</b>
            </div>
            <Bar shares={shares} rest={rest} />
            {shares && (
              <ul className="dsp-list">
                {shares.map((s) => (
                  <li key={s.id}>
                    <Row module={s.module} name={s.name} pct={s.pct} />
                  </li>
                ))}
                <li>
                  <Row name="Everything Else" pct={rest} />
                </li>
              </ul>
            )}
            {near && <p>Near the limit: a little more and the sound drops out. Try the Amp's Fitted Filter, a shorter Cab or fewer blocks.</p>}
          </div>,
          document.body,
        )}
    </>
  );
}

/** The load over the last minute: now (filled) and the peaks (line). */
function History({ limit }: { limit: number | null }) {
  const [over, setOver] = useState<number | null>(null);
  const list = dspHistory();
  const end = list[list.length - 1]?.at ?? 0;
  const x = (at: number) => 100 - ((end - at) / DSP_SPAN_MS) * 100;
  const line = (of: "dsp" | "peak") => list.map((s) => `${x(s.at).toFixed(2)},${(100 - clamp(s[of])).toFixed(2)}`).join(" L");
  const move = (e: PointerEvent<HTMLDivElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    setOver(((e.clientX - r.left) / r.width) * 100);
  };
  const near = over == null || !list.length ? null : list.reduce((a, s) => (Math.abs(x(s.at) - over) < Math.abs(x(a.at) - over) ? s : a));
  const highest = list.length ? Math.max(...list.map((s) => s.peak)) : 0;
  return (
    <section>
      <div className="dsp-section-head">
        <h3>Last Minute</h3>
        <span>{near ? `${Math.round((end - near.at) / 1000)} s ago: ${Math.round(near.dsp)}%, peak ${Math.round(near.peak)}%` : `Highest ${Math.round(highest)}%`}</span>
      </div>
      <div className="dsp-graph" onPointerMove={move} onPointerLeave={() => setOver(null)} role="img" aria-label={`DSP load over the last minute, highest ${Math.round(highest)}%`}>
        <svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden>
          <path className="dsp-grid" d="M0 50H100" />
          {limit != null && <path className="dsp-graph-limit" d={`M0 ${100 - limit}H100`} />}
          {list.length > 1 && (
            <>
              <path className="dsp-area" d={`M${x(list[0].at)},100 L${line("dsp")} L100,100Z`} />
              <path className="dsp-line" d={`M${line("dsp")}`} />
              <path className="dsp-peak" d={`M${line("peak")}`} />
            </>
          )}
          {near && <path className="dsp-cursor" d={`M${x(near.at)} 0V100`} />}
        </svg>
        <span className="dsp-axis">50%</span>
      </div>
      <div className="dsp-legend">
        <span className="dsp-key-load">Load</span>
        <span className="dsp-key-peak">Peak</span>
        {limit != null && <span className="dsp-key-limit">Overload guard ({limit}%)</span>}
      </div>
    </section>
  );
}

/** total null: there is no most (no bar then). */
export function Usage({ label, used, total, text }: { label: string; used: number; total: number | null; text: string }) {
  const part = total ? clamp((used / total) * 100) : 0;
  return (
    <li>
      <span>{label}</span>
      {total == null ? (
        <span aria-hidden />
      ) : (
        <span className={`dsp-usage ${part >= 90 ? "dsp-usage-full" : ""}`} aria-hidden>
          <span style={{ width: `${part}%` }} />
        </span>
      )}
      <span className="dsp-pct">{text}</span>
    </li>
  );
}

function Resources({ chain }: { chain: string }) {
  const mods = parseMods(useFw((s) => s.mods));
  const nam = useFw((s) => s.namSlots);
  const ir = useFw((s) => s.irSlots);
  const presets = useFw((s) => s.presets);
  // (asked again a moment after the chain changes, when its effects are loaded)
  useEffect(() => {
    fwJob({ type: "mods" });
    const t = setTimeout(() => fwJob({ type: "mods" }), 1500);
    return () => clearTimeout(t);
  }, [chain]);
  const slots = (label: string, list: (string | null)[]) => {
    const used = list.filter((x) => x != null).length;
    return list.length > 0 && <Usage label={label} used={used} total={noLimit(list) ? null : list.length} text={noLimit(list) ? String(used) : `${used} of ${list.length}`} />;
  };
  return (
    <section>
      <div className="dsp-section-head">
        <h3>Memory and Storage</h3>
        <button
          className="link"
          onClick={() => {
            setFwUi({ dsp: false, group: STORAGE_PAGE });
            goToPage("settings");
          }}
        >
          Open Storage
        </button>
      </div>
      <ul className="dsp-usages">
        {mods && <Usage label="Effect Code" used={mods.code[0]} total={mods.code[1]} text={`${size(mods.code[0])} of ${size(mods.code[1])}`} />}
        {mods && <Usage label="Effect Memory" used={mods.ram[0]} total={mods.ram[1]} text={`${size(mods.ram[0])} of ${size(mods.ram[1])}`} />}
        {slots("Amp Models", nam)}
        {slots("Cabinet IRs", ir)}
        {slots("Presets", presets)}
      </ul>
    </section>
  );
}

/** Counted since the pedal started. `bad`: more than none is worth a look. */
const HEALTH: { key: string; label: string; title: string; unit?: string; bad?: boolean }[] = [
  { key: "ovl", label: "Dropouts", title: "Times the processor fell behind and the sound cut out briefly, since the pedal started", bad: true },
  { key: "late", label: "Late Blocks", title: "Times the sound was processed late, but in time to be heard, since the pedal started" },
  { key: "err", label: "Audio Errors", title: "Errors on the way to and from the pedal's converters, since it started", bad: true },
  { key: "ua_under", label: "USB Playback Gaps", title: "Times the computer's audio didn't arrive in time" },
  { key: "rate", label: "Sample Rate", title: "Measured by the pedal", unit: " Hz" },
  { key: "ui_ms_max", label: "Slowest Screen Update", title: "The slowest since the last report", unit: " ms" },
  { key: "pass_ms_max", label: "Longest Main Loop Pass", title: "The longest since the last report: buttons, knobs and the screen wait for it", unit: " ms" },
];

export function FwDspPopup() {
  const open = useFwUi((s) => s.dsp);
  return open ? <DspDetails /> : null;
}

function DspDetails() {
  const { f, dsp, peak, shares, rest } = useDsp();
  const nam = useFw((s) => s.namSlots);
  const ir = useFw((s) => s.irSlots);
  const modules = useFw((s) => s.modules);
  const guard = useFw((s) => s.settings.ovl_guard);
  const at = useFw((s) => s.settings.ovl_limit);
  // (before build 101 the guard's limit was always 92%)
  const limit = guard == null || guard < 0.5 ? null : (LIMITS[Math.round(at ?? 4)] ?? 92);
  const on = chainOrder(f).map((id) => `${id}:${f[instBlock(id).on]}:${summary(instBlock(id), f, nam, ir, modules)}`).join();
  const up = num(f, "t");
  return (
    <Modal title="DSP and Resources" className="dsp-popup" onClose={() => setFwUi({ dsp: false })}>
      <section>
        <div className="dsp-total-row">
          <b>{Math.round(dsp)}%</b>
          <span>
            Peak {Math.round(peak)}% · {Math.max(0, Math.round(100 - peak))}% to spare
          </span>
        </div>
        <Bar shares={shares} rest={rest} limit={limit} />
        {shares ? (
          <ul className="dsp-list">
            {shares.map((s) => (
              <li key={s.id}>
                <BlockButton share={s} note={summary(instBlock(s.id), f, nam, ir, modules)} />
              </li>
            ))}
            <li title="The mixer, tuner, looper, drums, meters and the pedal's own sound handling">
              <Row name="Everything Else" pct={rest} />
            </li>
          </ul>
        ) : (
          <p className="dsp-hint">What each block takes shows with firmware 1.2.2-beta.5 or newer.</p>
        )}
      </section>
      <History limit={limit} />
      <Resources chain={on} />
      <section>
        <div className="dsp-section-head">
          <h3>Audio and System</h3>
          {up != null && <span>Running for {uptime(up)}</span>}
        </div>
        <dl className="dsp-health">
          {HEALTH.filter((h) => f[h.key] != null).map((h) => (
            <div key={h.key} title={h.title}>
              <dt>{h.label}</dt>
              <dd className={h.bad && Number(f[h.key]) > 0 ? "fw-tone-warn" : undefined}>
                {f[h.key]}
                {h.unit}
              </dd>
            </div>
          ))}
        </dl>
      </section>
    </Modal>
  );
}
