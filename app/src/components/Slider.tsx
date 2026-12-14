import { useRef } from "react";
import { useLiveValue, useWheel } from "../controls";
import "./Slider.css";

interface Props {
  label: string;
  /** null while unknown (not read from the pedal yet). */
  value: number | null;
  max?: number;
  format?: (v: number) => string;
  /** Fill from the middle (EQ, trim). */
  centred?: boolean;
  disabled: boolean;
  onChange: (value: number) => void;
}

/**
 * A horizontal level slider: click or drag along the track, scroll, or use the arrow keys.
 * Like the knob, it shows its own value while in use and sends at most one change per frame.
 */
export default function Slider({ label, value, max = 100, format = String, centred = false, disabled, onChange }: Props) {
  const { local, change: show, release } = useLiveValue(onChange);
  const track = useRef<HTMLDivElement>(null);
  const dragging = useRef(false);

  const shown = local ?? value;
  const off = disabled || value == null;

  const change = (v: number) => show(Math.max(0, Math.min(max, Math.round(v))));
  const at = (clientX: number) => {
    const r = track.current!.getBoundingClientRect();
    return ((clientX - r.left) / r.width) * max;
  };

  // scrolling moves the slider instead of the page
  useWheel(track, (e) => {
    if (off || shown == null) return;
    e.preventDefault();
    change(shown + (e.deltaY < 0 ? 1 : -1));
    release();
  });

  const frac = shown == null ? 0 : shown / max;
  const fill = centred
    ? { left: `${Math.min(frac, 0.5) * 100}%`, width: `${Math.abs(frac - 0.5) * 100}%` }
    : { left: "0%", width: `${frac * 100}%` };

  return (
    <div className={`slider ${off ? "slider-off" : ""} ${local != null ? "slider-active" : ""}`}>
      <span className="slider-label">{label}</span>
      <div
        ref={track}
        className="slider-track"
        role="slider"
        tabIndex={0}
        aria-label={label}
        aria-disabled={off || undefined}
        aria-valuemin={0}
        aria-valuemax={max}
        aria-valuenow={shown ?? undefined}
        aria-valuetext={shown == null ? "unknown" : format(shown)}
        onPointerDown={(e) => {
          if (off || e.button !== 0) return;
          e.currentTarget.setPointerCapture(e.pointerId);
          dragging.current = true;
          change(at(e.clientX));
        }}
        onPointerMove={(e) => dragging.current && change(at(e.clientX))}
        onPointerUp={() => {
          if (dragging.current) release();
          dragging.current = false;
        }}
        onKeyDown={(e) => {
          const step = { ArrowRight: 1, ArrowUp: 1, ArrowLeft: -1, ArrowDown: -1 }[e.key];
          if (off || shown == null || step == null) return;
          e.preventDefault();
          change(shown + step);
          release();
        }}
      >
        <span className="slider-fill" style={fill} />
        {shown != null && <span className="slider-thumb" style={{ left: `${frac * 100}%` }} />}
      </div>
      <span className="slider-value">{shown == null ? "—" : format(shown)}</span>
    </div>
  );
}
