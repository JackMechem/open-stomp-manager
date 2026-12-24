import { useRef } from "react";
import { useLiveValue, useWheel } from "../controls";
import "./Knob.css";

interface Props {
  label: string;
  /** 0–max. */
  value: number;
  /** Positions of the knob (100 unless given). */
  max?: number;
  /** The text for a value while it's being turned here (else the number, or ±n when bipolar). */
  format?: (value: number) => string;
  /** Where a double-click puts it (the centre unless given). */
  home?: number;
  /** The value as the pedal shows it; used unless the knob is being turned here. */
  display: string;
  /** 50 is the centre (EQ bands). */
  bipolar: boolean;
  /** The position its arc grows from when that isn't the start or the centre (a gain's 0 dB), so equal values look equal. */
  zero?: number;
  disabled: boolean;
  /** Bumped when the pedal changed this value, to play the highlight. */
  flash: number;
  onChange: (value: number) => void;
}

const SWEEP = 270; // degrees of travel
const START = -135; // angle of 0, clockwise from 12 o'clock
const R = 25;
const C = 32; // centre of the 64×64 view box

function polar(deg: number) {
  const a = ((deg - 90) * Math.PI) / 180;
  return [C + R * Math.cos(a), C + R * Math.sin(a)];
}

function arc(from: number, to: number) {
  const [a0, a1] = from <= to ? [from, to] : [to, from];
  const [x0, y0] = polar(a0);
  const [x1, y1] = polar(a1);
  return `M ${x0} ${y0} A ${R} ${R} 0 ${a1 - a0 > 180 ? 1 : 0} 1 ${x1} ${y1}`;
}


/**
 * A rotary knob. Drag up/down (Shift = fine), scroll, arrow keys (Page Up and Down: ten steps; Home, End: its ends), or double-click for the centre.
 * While turning it shows its own value, and it sends at most one change per frame.
 */
export default function Knob({ label, value, max = 100, format, home, display, bipolar, zero, disabled, flash, onChange }: Props) {
  const clamp = (v: number) => Math.max(0, Math.min(max, Math.round(v)));
  // drags, scrolls and keys move the same share of the travel whatever the resolution
  const scale = max / 100;
  const steps = (n: number) => (n < 0 ? -1 : 1) * Math.max(1, Math.round(Math.abs(n) * scale));
  // the value under the user's hand; null when the pedal's value is shown
  const { local, change: show, release } = useLiveValue(onChange);
  const drag = useRef<{ y: number; v: number } | null>(null);
  const shown = local ?? value;
  const change = (v: number) => show(clamp(v));

  const onPointerDown = (e: React.PointerEvent) => {
    if (disabled || e.button !== 0) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    drag.current = { y: e.clientY, v: shown };
  };
  const onPointerMove = (e: React.PointerEvent) => {
    const d = drag.current;
    if (!d) return;
    const perPixel = (e.shiftKey ? 0.1 : 0.5) * scale;
    const v = d.v + (d.y - e.clientY) * perPixel;
    if (clamp(v) !== shown) change(v);
  };
  const onPointerUp = () => {
    if (drag.current) release();
    drag.current = null;
  };
  // scrolling turns the knob instead of the page
  const el = useRef<HTMLDivElement>(null);
  useWheel(el, (e) => {
    if (disabled) return;
    e.preventDefault();
    change(shown + steps((e.deltaY < 0 ? 1 : -1) * (e.shiftKey ? 1 : 2)));
    release();
  });
  const onKeyDown = (e: React.KeyboardEvent) => {
    if (disabled) return;
    const step = { ArrowUp: 1, ArrowRight: 1, ArrowDown: -1, ArrowLeft: -1, PageUp: 10, PageDown: -10 }[e.key];
    const to = step != null ? shown + steps(step) : e.key === "Home" ? 0 : e.key === "End" ? max : null;
    if (to == null) return;
    e.preventDefault();
    change(to);
    release();
  };

  const angle = START + (shown / max) * SWEEP;
  const origin = bipolar ? 0 : zero != null ? START + (zero / max) * SWEEP : START;
  const centre = Math.round(max / 2);
  const text =
    local == null ? display : format ? format(local) : bipolar ? (local - centre > 0 ? `+${local - centre}` : `${local - centre}`) : `${local}`;

  return (
    <div
      ref={el}
      className={`knob ${disabled ? "knob-disabled" : ""} ${local != null ? "knob-active" : ""}`}
      role="slider"
      tabIndex={0}
      aria-disabled={disabled || undefined}
      aria-label={label}
      aria-valuemin={0}
      aria-valuemax={max}
      aria-valuenow={shown}
      aria-valuetext={text}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={onPointerUp}
      onPointerCancel={onPointerUp}
      onKeyDown={onKeyDown}
      onDoubleClick={() => !disabled && (change(home ?? centre), release())}
    >
      <div className="knob-dial">
        {flash > 0 && <span key={flash} className="flash" />}
        <svg viewBox="0 0 64 64">
          <path className="knob-track" d={arc(START, START + SWEEP)} />
          <path className="knob-value" d={arc(origin, angle)} />
          <circle className="knob-cap" cx={C} cy={C} r={17} />
          <line className="knob-pointer" x1={C} y1={C - 6} x2={C} y2={C - 14} transform={`rotate(${angle} ${C} ${C})`} />
        </svg>
      </div>
      <div className="knob-text">{text}</div>
      <div className="control-label">{label}</div>
    </div>
  );
}
