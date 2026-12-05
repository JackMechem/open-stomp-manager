// The EQ block drawn as an EQ: a response curve with a point per band, or a row of faders. The knob view
// is the ordinary parameter list (Detail). The view picked is remembered on this computer.

import { ChartLine, Faders, Gauge } from "@phosphor-icons/react";
import { useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore, type ReactNode } from "react";
import { flashKey, send, useStore } from "../store";
import type { Block, Param } from "../types";
import "./Eq.css";

/* ---- the view choice ---- */

export type EqView = "curve" | "faders" | "knobs";

const VIEWS: { id: EqView; label: string; icon: typeof ChartLine }[] = [
  { id: "curve", label: "Curve", icon: ChartLine },
  { id: "faders", label: "Faders", icon: Faders },
  { id: "knobs", label: "Knobs", icon: Gauge },
];

const VIEW_KEY = "open-stomp.eqView";
let view: EqView = (() => {
  try {
    const v = localStorage.getItem(VIEW_KEY);
    return VIEWS.some((x) => x.id === v) ? (v as EqView) : "curve";
  } catch {
    return "curve";
  }
})();
const viewListeners = new Set<() => void>();

function setView(v: EqView) {
  view = v;
  try {
    localStorage.setItem(VIEW_KEY, v);
  } catch {
    // blocked storage: the choice lasts until the app closes
  }
  viewListeners.forEach((l) => l());
}

export function useEqView() {
  return useSyncExternalStore(
    (l) => {
      viewListeners.add(l);
      return () => viewListeners.delete(l);
    },
    () => view,
  );
}

export function EqViewPicker() {
  const current = useEqView();
  return (
    <div className="eq-views" role="radiogroup" aria-label="EQ view">
      {VIEWS.map(({ id, label, icon: Icon }) => (
        <button key={id} role="radio" aria-checked={id === current} title={`Show the EQ as ${label.toLowerCase()}`} onClick={() => setView(id)}>
          <Icon size={15} weight={id === current ? "bold" : "regular"} />
          {label}
        </button>
      ))}
    </div>
  );
}

/* ---- bands ---- */

interface Band {
  slot: number;
  name: string;
  freq: number;
}

/** "62.5Hz" → 62.5, "1.2kHz" → 1200; null for GAIN, VOLUME and the like. */
function bandFreq(name: string): number | null {
  const m = /^(\d+(?:\.\d+)?)\s*(k?)Hz$/i.exec(name);
  return m ? parseFloat(m[1]) * (m[2] ? 1000 : 1) : null;
}

export function eqBands(block: Block): Band[] {
  const bands: Band[] = [];
  for (const p of block.params) {
    const freq = p.kind === "bipolar" ? bandFreq(p.name) : null;
    if (freq != null) bands.push({ slot: p.slot, name: p.name, freq });
  }
  return bands.sort((a, b) => a.freq - b.freq);
}

const clamp = (v: number) => Math.max(0, Math.min(100, Math.round(v)));
const signed = (v: number) => (v - 50 >= 0 ? `+${v - 50}` : `${v - 50}`);
const freqText = (f: number) => (f >= 1000 ? `${+(f / 1000).toFixed(2)} kHz` : `${+f.toFixed(1)} Hz`);

/**
 * Values being changed here, shown until the pedal's echo has had time to arrive, and sent at most once
 * per frame per band (as the knob does).
 */
function useLiveEdits(module: number) {
  const [local, setLocal] = useState<Record<number, number>>({});
  const pending = useRef(new Map<number, number>());
  const frame = useRef(0);
  const timers = useRef(new Map<number, ReturnType<typeof setTimeout>>());
  useEffect(
    () => () => {
      cancelAnimationFrame(frame.current);
      timers.current.forEach(clearTimeout);
    },
    [],
  );

  const change = (slot: number, v: number) => {
    v = clamp(v);
    setLocal((l) => (l[slot] === v ? l : { ...l, [slot]: v }));
    clearTimeout(timers.current.get(slot));
    pending.current.set(slot, v);
    if (!frame.current) {
      frame.current = requestAnimationFrame(() => {
        frame.current = 0;
        const changes = [...pending.current];
        pending.current.clear();
        for (const [s, value] of changes) send({ type: "setParam", module, slot: s, value });
      });
    }
  };
  const release = (slot: number) => {
    clearTimeout(timers.current.get(slot));
    timers.current.set(
      slot,
      setTimeout(
        () =>
          setLocal((l) => {
            const { [slot]: _, ...rest } = l;
            return rest;
          }),
        300,
      ),
    );
  };
  return { local, change, release };
}

interface ViewProps {
  module: number;
  bands: Band[];
  /** 0–100 by param slot, the values being changed here included. */
  values: Record<number, number>;
  editable: boolean;
  change: (slot: number, v: number) => void;
  release: (slot: number) => void;
}

/* ---- the curve ---- */

const H = 248;
const PAD = { l: 38, r: 14, t: 16, b: 28 };
const FMIN = 20;
const FMAX = 20000;
/** Units (knob steps from the centre) from the middle line to the top of the plot. */
const RANGE = 56;
/**
 * The curve's shape needs a gain in dB; the pedal doesn't say what its ±50 steps are worth, so ±12 dB is
 * assumed. It only changes how wide a boosted band looks, not where its point sits.
 */
const DB_PER_UNIT = 12 / 50;
const FREQ_LABELS: [number, string][] = [
  [20, "20"],
  [50, "50"],
  [100, "100"],
  [200, "200"],
  [500, "500"],
  [1000, "1k"],
  [2000, "2k"],
  [5000, "5k"],
  [10000, "10k"],
  [20000, "20k"],
];
const LEVELS = [50, 25, 0, -25, -50];

/** Q for bands spaced like these: an octave apart gives the usual 1.41. */
function bandQ(bands: Band[]) {
  if (bands.length < 2) return 1.41;
  const octaves = Math.log2(bands[bands.length - 1].freq / bands[0].freq) / (bands.length - 1);
  const r = 2 ** octaves;
  return Math.sqrt(r) / (r - 1);
}

/** The summed response of peaking filters at frequency f, in units. */
function response(bands: Band[], values: Record<number, number>, q: number, f: number) {
  let db = 0;
  for (const b of bands) {
    const g = (values[b.slot] ?? 50) - 50;
    if (!g) continue;
    const a = 10 ** ((g * DB_PER_UNIT) / 40);
    const x = f / b.freq;
    const r = (1 - x * x) ** 2;
    db += 10 * Math.log10((r + ((x * a) / q) ** 2) / (r + (x / (a * q)) ** 2));
  }
  return db / DB_PER_UNIT;
}

function NodeFlash({ module, slot, cx, cy }: { module: number; slot: number; cx: number; cy: number }) {
  const flash = useStore((s) => s.flashes[flashKey(module, slot)] ?? 0);
  return flash > 0 ? <circle key={flash} className="eq-node-flash" cx={cx} cy={cy} r={7} /> : null;
}

function Curve({ module, bands, values, editable, change, release }: ViewProps) {
  const wrap = useRef<HTMLDivElement>(null);
  const svg = useRef<SVGSVGElement>(null);
  const nodes = useRef<Record<number, SVGCircleElement | null>>({});
  const [width, setWidth] = useState(0);
  const [hover, setHover] = useState<number | null>(null);
  const [focus, setFocus] = useState<number | null>(null);
  const [drag, setDrag] = useState<number | null>(null);

  useLayoutEffect(() => {
    const el = wrap.current!;
    const ro = new ResizeObserver(() => setWidth(el.clientWidth));
    ro.observe(el);
    setWidth(el.clientWidth);
    return () => ro.disconnect();
  }, []);

  const plotW = Math.max(0, width - PAD.l - PAD.r);
  const plotH = H - PAD.t - PAD.b;
  const x = (f: number) => PAD.l + (Math.log(f / FMIN) / Math.log(FMAX / FMIN)) * plotW;
  const y = (u: number) => PAD.t + ((RANGE - Math.max(-RANGE, Math.min(RANGE, u))) / (2 * RANGE)) * plotH;
  const q = bandQ(bands);

  // the curve, one point every few pixels
  let line = "";
  if (plotW > 0) {
    const steps = Math.max(2, Math.round(plotW / 3));
    for (let i = 0; i <= steps; i++) {
      const f = FMIN * (FMAX / FMIN) ** (i / steps);
      line += `${i ? "L" : "M"}${(PAD.l + (i / steps) * plotW).toFixed(1)} ${y(response(bands, values, q, f)).toFixed(1)}`;
    }
  }
  const area = line && `${line}L${PAD.l + plotW} ${y(0)}L${PAD.l} ${y(0)}Z`;

  const point = (e: { clientX: number; clientY: number }) => {
    const r = svg.current!.getBoundingClientRect();
    return { px: e.clientX - r.left, py: e.clientY - r.top };
  };
  const nearest = (px: number) => {
    let best = bands[0];
    for (const b of bands) if (Math.abs(x(b.freq) - px) < Math.abs(x(best.freq) - px)) best = b;
    return best.slot;
  };
  const valueAt = (py: number) => 50 + RANGE - ((py - PAD.t) / plotH) * 2 * RANGE;

  // scrolling over the plot moves the band under the pointer, which needs a non-passive listener
  const onWheel = useRef<(e: WheelEvent) => void>(undefined);
  onWheel.current = (e) => {
    const slot = hover ?? focus;
    if (!editable || slot == null) return;
    e.preventDefault();
    change(slot, values[slot] + (e.deltaY < 0 ? 1 : -1));
    release(slot);
  };
  useEffect(() => {
    const node = svg.current;
    const handler = (e: WheelEvent) => onWheel.current?.(e);
    node?.addEventListener("wheel", handler, { passive: false });
    return () => node?.removeEventListener("wheel", handler);
  }, []);

  const onKeyDown = (e: React.KeyboardEvent, i: number) => {
    const b = bands[i];
    const step = { ArrowUp: 1, ArrowDown: -1, PageUp: 10, PageDown: -10 }[e.key];
    if (step != null) {
      e.preventDefault();
      if (!editable) return;
      change(b.slot, values[b.slot] + step);
      release(b.slot);
    } else if (e.key === "ArrowLeft" || e.key === "ArrowRight") {
      e.preventDefault();
      const next = bands[i + (e.key === "ArrowLeft" ? -1 : 1)];
      if (next) nodes.current[next.slot]?.focus();
    } else if (e.key === "Home" && editable) {
      e.preventDefault();
      change(b.slot, 50);
      release(b.slot);
    }
  };

  const shown = drag ?? hover ?? focus;
  const shownBand = bands.find((b) => b.slot === shown);

  return (
    <div ref={wrap} className={`eq-curve ${editable ? "" : "eq-locked"}`}>
      <svg
        ref={svg}
        width={width}
        height={H}
        viewBox={`0 0 ${width} ${H}`}
        onPointerDown={(e) => {
          if (!editable || e.button !== 0) return;
          const { px, py } = point(e);
          if (px < PAD.l - 8 || px > PAD.l + plotW + 8) return;
          e.currentTarget.setPointerCapture(e.pointerId);
          const slot = nearest(px);
          setDrag(slot);
          change(slot, valueAt(py));
          nodes.current[slot]?.focus({ preventScroll: true });
        }}
        onPointerMove={(e) => {
          const { px, py } = point(e);
          if (drag != null) change(drag, valueAt(py));
          else if (px >= PAD.l - 8 && px <= PAD.l + plotW + 8 && py >= PAD.t - 8 && py <= PAD.t + plotH + 8) setHover(nearest(px));
          else setHover(null);
        }}
        onPointerUp={() => {
          if (drag != null) release(drag);
          setDrag(null);
        }}
        onPointerCancel={() => {
          if (drag != null) release(drag);
          setDrag(null);
        }}
        onPointerLeave={() => setHover(null)}
        onDoubleClick={(e) => {
          if (!editable) return;
          const slot = nearest(point(e).px);
          change(slot, 50);
          release(slot);
        }}
      >
        <rect className="eq-plot" x={PAD.l} y={PAD.t} width={plotW} height={plotH} rx={4} />
        {/* grid: a line per decade step, fainter ones between */}
        {plotW > 0 &&
          [2, 3, 4, 5, 6, 7, 8, 9, 10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 200, 300, 400, 500, 600, 700, 800, 900, 1000].map((m) => {
            const f = m * 20;
            if (f >= FMAX) return null;
            const major = FREQ_LABELS.some(([lf]) => lf === f);
            return <line key={f} className={major ? "eq-grid" : "eq-grid-minor"} x1={x(f)} x2={x(f)} y1={PAD.t} y2={PAD.t + plotH} />;
          })}
        {LEVELS.map((u) => (
          <g key={u}>
            <line className={u === 0 ? "eq-zero" : "eq-grid"} x1={PAD.l} x2={PAD.l + plotW} y1={y(u)} y2={y(u)} />
            <text className="eq-axis" x={PAD.l - 8} y={y(u)} textAnchor="end" dominantBaseline="middle">
              {u > 0 ? `+${u}` : u}
            </text>
          </g>
        ))}
        {plotW > 0 &&
          FREQ_LABELS.map(([f, label], i) => (
            <text
              key={f}
              className="eq-axis"
              x={x(f)}
              y={H - 8}
              textAnchor={i === 0 ? "start" : i === FREQ_LABELS.length - 1 ? "end" : "middle"}
            >
              {label}
            </text>
          ))}

        {area && <path className="eq-area" d={area} />}
        {line && <path className="eq-line" d={line} />}

        {plotW > 0 &&
          bands.map((b, i) => {
            const v = values[b.slot];
            const cx = x(b.freq);
            const cy = y(v - 50);
            const lit = b.slot === shown;
            return (
              <g key={b.slot} className={`eq-node ${lit ? "eq-node-lit" : ""} ${b.slot === drag ? "eq-node-drag" : ""}`}>
                <line className="eq-stem" x1={cx} x2={cx} y1={y(0)} y2={cy} />
                <NodeFlash module={module} slot={b.slot} cx={cx} cy={cy} />
                <circle
                  ref={(el) => {
                    nodes.current[b.slot] = el;
                  }}
                  className="eq-handle"
                  cx={cx}
                  cy={cy}
                  r={lit ? 7 : 5.5}
                  tabIndex={0}
                  role="slider"
                  aria-label={b.name}
                  aria-valuemin={0}
                  aria-valuemax={100}
                  aria-valuenow={v}
                  aria-valuetext={signed(v)}
                  aria-readonly={!editable}
                  onFocus={() => setFocus(b.slot)}
                  onBlur={() => setFocus((f) => (f === b.slot ? null : f))}
                  onKeyDown={(e) => onKeyDown(e, i)}
                />
              </g>
            );
          })}

        {shownBand && plotW > 0 && <Tip x={x(shownBand.freq)} y={y(values[shownBand.slot] - 50)} min={PAD.l} max={PAD.l + plotW} text={`${freqText(shownBand.freq)}  ${signed(values[shownBand.slot])}`} />}
      </svg>
    </div>
  );
}

/** The band's frequency and value, above its point (below it when the point is near the top). */
function Tip({ x, y, min, max, text }: { x: number; y: number; min: number; max: number; text: string }) {
  const w = text.length * 6.6 + 18;
  const h = 24;
  const left = Math.max(min, Math.min(max - w, x - w / 2));
  const top = y - h - 14 < PAD.t ? y + 14 : y - h - 14;
  return (
    <g className="eq-tip" pointerEvents="none">
      <rect x={left} y={top} width={w} height={h} rx={5} />
      <text x={left + w / 2} y={top + h / 2} textAnchor="middle" dominantBaseline="central">
        {text}
      </text>
    </g>
  );
}

/* ---- the faders ---- */

const FADER_H = 176;

function FaderFlash({ module, slot }: { module: number; slot: number }) {
  const flash = useStore((s) => s.flashes[flashKey(module, slot)] ?? 0);
  return flash > 0 ? <span key={flash} className="flash" /> : null;
}

function FaderRow({ module, bands, values, editable, change, release }: ViewProps) {
  const row = useRef<HTMLDivElement>(null);
  const drag = useRef<{ slot: number; el: HTMLElement } | null>(null);
  const [active, setActive] = useState<number | null>(null);

  const valueAt = (el: HTMLElement, clientY: number) => {
    const r = el.getBoundingClientRect();
    return 100 - ((clientY - r.top) / r.height) * 100;
  };

  // scrolling over a fader moves it instead of the page, which needs a non-passive listener
  const onWheel = useRef<(e: WheelEvent) => void>(undefined);
  onWheel.current = (e) => {
    const el = (e.target as HTMLElement).closest<HTMLElement>("[data-slot]");
    if (!editable || !el) return;
    e.preventDefault();
    const slot = Number(el.dataset.slot);
    change(slot, values[slot] + (e.deltaY < 0 ? 1 : -1));
    release(slot);
  };
  useEffect(() => {
    const node = row.current;
    const handler = (e: WheelEvent) => onWheel.current?.(e);
    node?.addEventListener("wheel", handler, { passive: false });
    return () => node?.removeEventListener("wheel", handler);
  }, []);

  return (
    <div ref={row} className={`eq-faders ${editable ? "" : "eq-locked"}`}>
      {bands.map((b) => {
        const v = values[b.slot];
        const frac = v / 100;
        return (
          <div key={b.slot} className={`eq-fader ${active === b.slot ? "eq-fader-active" : ""}`}>
            <span className="eq-fader-value">{signed(v)}</span>
            <div
              className="eq-fader-track"
              data-slot={b.slot}
              style={{ height: FADER_H }}
              role="slider"
              tabIndex={0}
              aria-label={b.name}
              aria-orientation="vertical"
              aria-valuemin={0}
              aria-valuemax={100}
              aria-valuenow={v}
              aria-valuetext={signed(v)}
              aria-readonly={!editable}
              onPointerDown={(e) => {
                if (!editable || e.button !== 0) return;
                e.currentTarget.setPointerCapture(e.pointerId);
                drag.current = { slot: b.slot, el: e.currentTarget };
                setActive(b.slot);
                change(b.slot, valueAt(e.currentTarget, e.clientY));
              }}
              onPointerMove={(e) => drag.current && change(drag.current.slot, valueAt(drag.current.el, e.clientY))}
              onPointerUp={() => {
                if (drag.current) release(drag.current.slot);
                drag.current = null;
                setActive(null);
              }}
              onPointerCancel={() => {
                if (drag.current) release(drag.current.slot);
                drag.current = null;
                setActive(null);
              }}
              onDoubleClick={() => editable && (change(b.slot, 50), release(b.slot))}
              onKeyDown={(e) => {
                const step = { ArrowUp: 1, ArrowRight: 1, ArrowDown: -1, ArrowLeft: -1, PageUp: 10, PageDown: -10 }[e.key];
                if (step == null) return;
                e.preventDefault();
                if (!editable) return;
                change(b.slot, values[b.slot] + step);
                release(b.slot);
              }}
            >
              <FaderFlash module={module} slot={b.slot} />
              <span className="eq-fader-rail" />
              <span className="eq-fader-centre" />
              <span
                className="eq-fader-fill"
                style={{ bottom: `${Math.min(frac, 0.5) * 100}%`, height: `${Math.abs(frac - 0.5) * 100}%` }}
              />
              <span className="eq-fader-cap" style={{ bottom: `${frac * 100}%` }} />
            </div>
            <span className="eq-fader-label" title={freqText(b.freq)}>
              {b.name}
            </span>
          </div>
        );
      })}
    </div>
  );
}

/* ---- the panel ---- */

interface Props {
  block: Block;
  view: Exclude<EqView, "knobs">;
  editable: boolean;
  /** Draws one of the block's other params (GAIN, VOLUME) as Detail does. */
  renderParam: (p: Param) => ReactNode;
}

export default function EqPanel({ block, view, editable, renderParam }: Props) {
  const { local, change, release } = useLiveEdits(block.module);
  const bands = eqBands(block);
  const bandSlots = new Set(bands.map((b) => b.slot));
  const others = block.params.filter((p) => !bandSlots.has(p.slot));
  const values: Record<number, number> = {};
  for (const p of block.params) values[p.slot] = local[p.slot] ?? p.value;

  const props: ViewProps = { module: block.module, bands, values, editable, change, release };
  return (
    <div className={`eq eq-${view}-view`}>
      <div className="eq-main">{view === "curve" ? <Curve {...props} /> : <FaderRow {...props} />}</div>
      {others.length > 0 && <div className="eq-others">{others.map(renderParam)}</div>}
    </div>
  );
}
