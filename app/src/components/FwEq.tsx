// Custom firmware (private): an EQ type's response curve, computed as the pedal computes it (fwEq.ts, a port of
// eq_design.h), with a point per band: drag it (frequency and gain on the Parametric type, gain on the graphic
// ones), scroll over a peak for its Q, double-click for 0 dB (a cut: off). Used for the EQ block and the global EQ.

import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { response, G10_HZ, G6_HZ, EQT_G6, EQT_PARAM } from "../fwEq";
import { formatValue, hzText, isLog, type FwParam } from "../fwParams";
import "./Eq.css";

const H = 248;
const PAD = { l: 38, r: 14, t: 16, b: 28 };
const FMIN = 20;
const FMAX = 20000;
/** ±18 dB, as the pedal's own panel. */
const RANGE = 18;
const LEVELS = [18, 12, 6, 0, -6, -12, -18];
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

/** A band's point: the knobs it moves (indices into the type's params). */
interface Node {
  label: string;
  hz: number | null;
  /** Fixed frequency of a graphic band. */
  fixed?: number;
  db: number | null;
  q: number | null;
  cut?: "low" | "high";
}

/** Parametric (eq_design.h knob order): low cut, bass shelf, three peaks, treble shelf, high cut. */
const PAR_NODES: Node[] = [
  { label: "Low cut", hz: 0, db: null, q: null, cut: "low" },
  { label: "Bass", hz: 2, db: 1, q: null },
  { label: "Low mid", hz: 4, db: 3, q: 5 },
  { label: "Mid", hz: 7, db: 6, q: 8 },
  { label: "High mid", hz: 10, db: 9, q: 11 },
  { label: "Treble", hz: 13, db: 12, q: null },
  { label: "High cut", hz: 14, db: null, q: null, cut: "high" },
];

function nodesOf(type: number, params: FwParam[]): Node[] {
  if (type === EQT_PARAM) return PAR_NODES;
  const f = type === EQT_G6 ? G6_HZ : G10_HZ;
  return f.map((hz, i) => ({ label: params[i]?.label ?? `${hz} Hz`, hz: null, fixed: hz, db: i, q: null }));
}

interface Props {
  type: number;
  /** The type's controls, in eq_design.h order, and their values (null: not known yet). */
  params: FwParam[];
  values: (number | null)[];
  editable: boolean;
  onSet: (key: string, value: number) => void;
}

export default function FwEq({ type, params, values, editable, onSet }: Props) {
  const wrap = useRef<HTMLDivElement>(null);
  const svg = useRef<SVGSVGElement>(null);
  const [width, setWidth] = useState(0);
  const [hover, setHover] = useState<number | null>(null);
  const [drag, setDrag] = useState<number | null>(null);
  // values being dragged here, until the pedal's echo has had time to arrive
  const [local, setLocal] = useState<Record<number, number>>({});
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const pending = useRef(new Map<number, number>());
  const frame = useRef(0);
  useEffect(() => () => (cancelAnimationFrame(frame.current), clearTimeout(timer.current)), []);

  useLayoutEffect(() => {
    const el = wrap.current!;
    const ro = new ResizeObserver(() => setWidth(el.clientWidth));
    ro.observe(el);
    setWidth(el.clientWidth);
    return () => ro.disconnect();
  }, []);

  const v = (i: number) => local[i] ?? values[i];
  const k = params.map((_, i) => v(i) ?? 0);
  const known = values.every((x) => x != null);
  const nodes = nodesOf(type, params);

  const clampTo = (i: number, x: number) => {
    const p = params[i];
    const c = Math.max(p.lo, Math.min(p.hi, x));
    if (p.fmt === "db") return Math.round(c);
    if (p.fmt === "q") return Math.round(c * 100) / 100;
    if (isLog(p)) return c < 100 ? Math.round(c * 10) / 10 : c < 1000 ? Math.round(c) : Math.round(c / 10) * 10;
    return c;
  };
  const change = (changes: [number, number][]) => {
    const next = { ...local };
    for (const [i, x] of changes) {
      const c = clampTo(i, x);
      next[i] = c;
      pending.current.set(i, c);
    }
    setLocal(next);
    clearTimeout(timer.current);
    if (!frame.current) {
      frame.current = requestAnimationFrame(() => {
        frame.current = 0;
        for (const [i, x] of pending.current) onSet(params[i].key, x);
        pending.current.clear();
      });
    }
  };
  const release = () => {
    clearTimeout(timer.current);
    timer.current = setTimeout(() => setLocal({}), 500);
  };

  const plotW = Math.max(0, width - PAD.l - PAD.r);
  const plotH = H - PAD.t - PAD.b;
  const x = (f: number) => PAD.l + (Math.log(f / FMIN) / Math.log(FMAX / FMIN)) * plotW;
  const fAt = (px: number) => FMIN * (FMAX / FMIN) ** ((px - PAD.l) / Math.max(1, plotW));
  const y = (d: number) => PAD.t + ((RANGE - Math.max(-RANGE, Math.min(RANGE, d))) / (2 * RANGE)) * plotH;
  const dbAt = (py: number) => RANGE - ((py - PAD.t) / plotH) * 2 * RANGE;

  // the curve, one point every few pixels
  let line = "";
  let area = "";
  if (plotW > 0 && known) {
    const steps = Math.max(2, Math.round(plotW / 3));
    const fs = Array.from({ length: steps + 1 }, (_, i) => FMIN * (FMAX / FMIN) ** (i / steps));
    const dbs = response(type, k, fs);
    line = dbs.map((d, i) => `${i ? "L" : "M"}${(PAD.l + (i / steps) * plotW).toFixed(1)} ${y(d).toFixed(1)}`).join("");
    area = `${line}L${PAD.l + plotW} ${y(0)}L${PAD.l} ${y(0)}Z`;
  }

  const nodeHz = (n: Node) => n.fixed ?? (n.hz != null ? k[n.hz] : 1000);
  const nodeDb = (n: Node) => {
    if (n.db != null) return k[n.db];
    return response(type, k, [nodeHz(n)])[0];
  };
  const isOff = (n: Node) => (n.cut === "low" ? k[n.hz!] <= params[n.hz!].lo * 1.0001 : n.cut === "high" ? k[n.hz!] >= params[n.hz!].hi * 0.9999 : false);

  const point = (e: { clientX: number; clientY: number }) => {
    const r = svg.current!.getBoundingClientRect();
    return { px: e.clientX - r.left, py: e.clientY - r.top };
  };
  const nearest = (px: number) => {
    let best = 0;
    nodes.forEach((n, i) => {
      if (Math.abs(x(nodeHz(n)) - px) < Math.abs(x(nodeHz(nodes[best])) - px)) best = i;
    });
    return best;
  };
  const moveTo = (i: number, px: number, py: number) => {
    const n = nodes[i];
    const c: [number, number][] = [];
    if (n.hz != null) c.push([n.hz, fAt(px)]);
    if (n.db != null) c.push([n.db, dbAt(py)]);
    change(c);
  };
  const reset = (i: number) => {
    const n = nodes[i];
    if (n.cut) change([[n.hz!, n.cut === "low" ? params[n.hz!].lo : params[n.hz!].hi]]);
    else if (n.db != null) change([[n.db, 0]]);
    release();
  };

  // scrolling over a point: a peak's Q, else its gain (needs a non-passive listener)
  const onWheel = useRef<(e: WheelEvent) => void>(undefined);
  onWheel.current = (e) => {
    if (!editable || hover == null || !known) return;
    e.preventDefault();
    const n = nodes[hover];
    const up = e.deltaY < 0;
    if (n.q != null) change([[n.q, k[n.q] * (up ? 1.08 : 1 / 1.08)]]);
    else if (n.db != null) change([[n.db, k[n.db] + (up ? 1 : -1)]]);
    else if (n.hz != null) change([[n.hz, k[n.hz] * (up ? 1.06 : 1 / 1.06)]]);
    release();
  };
  useEffect(() => {
    const node = svg.current;
    const handler = (e: WheelEvent) => onWheel.current?.(e);
    node?.addEventListener("wheel", handler, { passive: false });
    return () => node?.removeEventListener("wheel", handler);
  }, []);

  const lit = drag ?? hover;
  const tip = (i: number) => {
    const n = nodes[i];
    const parts = [n.label];
    if (n.hz != null) parts.push(isOff(n) ? "Off" : hzText(k[n.hz]));
    if (n.db != null) parts.push(formatValue(params[n.db], k[n.db]));
    if (n.q != null) parts.push(`Q ${formatValue(params[n.q], k[n.q])}`);
    return parts.join("  ");
  };

  return (
    <div ref={wrap} className={`eq-curve ${editable ? "" : "eq-locked"}`}>
      <svg
        ref={svg}
        width={width}
        height={H}
        viewBox={`0 0 ${width} ${H}`}
        onPointerDown={(e) => {
          if (!editable || !known || e.button !== 0) return;
          const { px, py } = point(e);
          if (px < PAD.l - 8 || px > PAD.l + plotW + 8) return;
          e.currentTarget.setPointerCapture(e.pointerId);
          const i = nearest(px);
          setDrag(i);
          moveTo(i, px, py);
        }}
        onPointerMove={(e) => {
          const { px, py } = point(e);
          if (drag != null) moveTo(drag, px, py);
          else if (px >= PAD.l - 8 && px <= PAD.l + plotW + 8 && py >= PAD.t - 8 && py <= PAD.t + plotH + 8) setHover(nearest(px));
          else setHover(null);
        }}
        onPointerUp={() => {
          if (drag != null) release();
          setDrag(null);
        }}
        onPointerCancel={() => {
          if (drag != null) release();
          setDrag(null);
        }}
        onPointerLeave={() => setHover(null)}
        onDoubleClick={(e) => editable && known && reset(nearest(point(e).px))}
      >
        <rect className="eq-plot" x={PAD.l} y={PAD.t} width={plotW} height={plotH} rx={4} />
        {plotW > 0 &&
          [2, 3, 4, 5, 6, 7, 8, 9, 10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 200, 300, 400, 500, 600, 700, 800, 900, 1000].map((m) => {
            const f = m * 20;
            if (f >= FMAX) return null;
            const major = FREQ_LABELS.some(([lf]) => lf === f);
            return <line key={f} className={major ? "eq-grid" : "eq-grid-minor"} x1={x(f)} x2={x(f)} y1={PAD.t} y2={PAD.t + plotH} />;
          })}
        {LEVELS.map((d) => (
          <g key={d}>
            <line className={d === 0 ? "eq-zero" : "eq-grid"} x1={PAD.l} x2={PAD.l + plotW} y1={y(d)} y2={y(d)} />
            <text className="eq-axis" x={PAD.l - 8} y={y(d)} textAnchor="end" dominantBaseline="middle">
              {d > 0 ? `+${d}` : d}
            </text>
          </g>
        ))}
        {plotW > 0 &&
          FREQ_LABELS.map(([f, label], i) => (
            <text key={f} className="eq-axis" x={x(f)} y={H - 8} textAnchor={i === 0 ? "start" : i === FREQ_LABELS.length - 1 ? "end" : "middle"}>
              {label}
            </text>
          ))}
        {area && <path className="eq-area" d={area} />}
        {line && <path className="eq-line" d={line} />}
        {plotW > 0 &&
          known &&
          nodes.map((n, i) => {
            const cx = x(Math.max(FMIN, Math.min(FMAX, nodeHz(n))));
            const cy = y(nodeDb(n));
            const on = i === lit;
            return (
              <g key={i} className={`eq-node ${on ? "eq-node-lit" : ""} ${i === drag ? "eq-node-drag" : ""}`} opacity={isOff(n) ? 0.45 : 1}>
                {n.db != null && <line className="eq-stem" x1={cx} x2={cx} y1={y(0)} y2={cy} />}
                <circle className="eq-handle" cx={cx} cy={cy} r={on ? 7 : 5.5} aria-label={tip(i)} />
              </g>
            );
          })}
        {lit != null && plotW > 0 && known && (
          <Tip x={x(Math.max(FMIN, Math.min(FMAX, nodeHz(nodes[lit]))))} y={y(nodeDb(nodes[lit]))} min={PAD.l} max={PAD.l + plotW} text={tip(lit)} />
        )}
      </svg>
    </div>
  );
}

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
