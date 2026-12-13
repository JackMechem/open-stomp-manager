// The pedal, drawn as it looks (after the docs site's live demo, open-stomp-site PedalDemo.vue): its screen mirrored
// in the bezel, and its controls working it through the firmware's remote (`ui …`, commands.h): the EDIT knob turns
// (dragged round, or the wheel), presses (a click) and holds (held down); HOME, SYS, SAVE and G-EQ; the footswitches,
// and both at once (a tap, or held: the tuner). The module buttons' lights show which blocks are on; the remote can't
// press them. The MASTER knob shows the pedal's level (it's set on the pedal).
import { useEffect, useRef, useState, type ReactNode } from "react";
import { fwJob, num, useFwStatus } from "../fw";
import { BLOCKS } from "../fwParams";
import "./PedalFace.css";

export type PedalModel = "full" | "lite" | "tiny";

const send = (action: string, count: number | null = null) => fwJob({ type: "ui", action, count });

// the module buttons (stage units, as the demo): label, and the block whose light it is
const MODS = ["GATE", "OD/FX", "AMP", "CAB", "EQ", "MOD", "DEL", "REV"].map((label, i) => ({ label, x: 58 + i * 70, block: BLOCKS[i] }));
const SMALL = [
  { action: "geqbtn", label: "G-EQ", title: "The Global EQ button" },
  { action: "sys", label: "SYS", title: "The System (Settings) button" },
  { action: "savebtn", label: "SAVE", title: "The Save button" },
  { action: "back", label: "HOME", title: "The Home (Back) button", key: "⌫" },
].map((b, i) => ({ ...b, x: 386 + i * 48 }));
const PAIRS = [
  { label: "LOOP", x: 373 },
  { label: "DRUM", x: 513 },
];

const BODY_W = 600;
const BODY_H = 460;
const TINY_W = 480;
const TINY_H = 410;

/** The EDIT knob: one step per 15° dragged round it, or a wheel notch; a click presses, holding it down holds. */
function EditKnob({ x, y, small }: { x: number; y: number; small?: boolean }) {
  const [angle, setAngle] = useState(0);
  const [down, setDown] = useState(false);
  const drag = useRef<{ id: number; cx: number; cy: number; a: number | null; acc: number; turned: boolean; sx: number; sy: number; timer: number } | null>(null);
  const turn = (n: number) => {
    if (!n) return;
    send(n > 0 ? "cw" : "ccw", Math.abs(n));
    setAngle((a) => a + n * 15);
  };
  const angleAt = (cx: number, cy: number, e: React.PointerEvent) =>
    Math.hypot(e.clientX - cx, e.clientY - cy) < 8 ? null : (Math.atan2(e.clientX - cx, -(e.clientY - cy)) * 180) / Math.PI;
  return (
    <div
      className={`pf-knob pf-edit ${small ? "pf-knob-sm" : ""} ${down ? "down" : ""}`}
      style={{ left: x, top: y }}
      role="slider"
      tabIndex={0}
      aria-label="Edit knob: arrow keys turn it, Enter presses it"
      aria-valuetext="Turn, press or hold"
      title="The EDIT knob: drag round it or use the wheel to turn it, click to press it, hold it down to hold"
      onWheel={(e) => turn(e.deltaY > 0 ? 1 : -1)}
      onPointerDown={(e) => {
        e.preventDefault();
        (e.currentTarget as Element).setPointerCapture(e.pointerId);
        const r = e.currentTarget.getBoundingClientRect();
        const cx = r.left + r.width / 2;
        const cy = r.top + r.height / 2;
        const timer = window.setTimeout(() => {
          if (drag.current && !drag.current.turned) {
            setDown(true);
            send("hold");
          }
        }, 500);
        drag.current = { id: e.pointerId, cx, cy, a: angleAt(cx, cy, e), acc: 0, turned: false, sx: e.clientX, sy: e.clientY, timer };
      }}
      onPointerMove={(e) => {
        const d = drag.current;
        if (!d || e.pointerId !== d.id || down) return;
        if (!d.turned && Math.hypot(e.clientX - d.sx, e.clientY - d.sy) < 4) return;
        if (!d.turned) {
          d.turned = true;
          clearTimeout(d.timer);
        }
        const a = angleAt(d.cx, d.cy, e);
        if (a == null) return;
        if (d.a != null) d.acc += ((a - d.a + 540) % 360) - 180;
        d.a = a;
        const steps = Math.trunc(d.acc / 15 + Math.sign(d.acc) * 1e-6);
        if (steps) {
          d.acc -= steps * 15;
          turn(steps);
        }
      }}
      onPointerUp={() => {
        const d = drag.current;
        if (!d) return;
        clearTimeout(d.timer);
        if (!d.turned && !down) send("press");
        setDown(false);
        drag.current = null;
      }}
      onPointerCancel={() => {
        if (drag.current) clearTimeout(drag.current.timer);
        drag.current = null;
        setDown(false);
      }}
    >
      <div className="pf-knob-cap" style={{ transform: `rotate(${angle}deg)` }} />
    </div>
  );
}

/** The MASTER knob, where the pedal's level has it (read only: it's turned on the pedal). */
function MasterKnob({ x, y, level, small }: { x: number; y: number; level: number | null; small?: boolean }) {
  return (
    <div
      className={`pf-knob pf-master ${small ? "pf-knob-sm" : ""}`}
      style={{ left: x, top: y }}
      role="img"
      aria-label={`Master: ${level == null ? "unknown" : `${Math.round(level * 100)}%`}`}
      title={`Master ${level == null ? "" : `${Math.round(level * 100)}% `}(turned on the pedal)`}
    >
      <div className="pf-knob-cap" style={{ transform: `rotate(${-135 + 270 * (level ?? 0)}deg)` }}>
        <i />
      </div>
    </div>
  );
}

/** A button that's pressed on release, shown down while held. */
function Press({ className, style, label, title, onPress, children }: { className: string; style: React.CSSProperties; label: string; title?: string; onPress: () => void; children?: ReactNode }) {
  const [down, setDown] = useState(false);
  return (
    <button
      className={`${className} ${down ? "down" : ""}`}
      style={style}
      aria-label={label}
      title={title}
      onPointerDown={() => setDown(true)}
      onPointerUp={() => setDown(false)}
      onPointerLeave={() => setDown(false)}
      onClick={onPress}
    >
      {children}
    </button>
  );
}

/** Both footswitches: a tap (the next mode, by default), or held for 0.6 s (the tuner, by default). */
function BothSwitches({ className }: { className: string }) {
  const [down, setDown] = useState(false);
  const timer = useRef<number | null>(null);
  const held = useRef(false);
  const release = (tap: boolean) => {
    if (timer.current != null) clearTimeout(timer.current);
    timer.current = null;
    if (tap && !held.current) send("fsboth");
    held.current = false;
    setDown(false);
  };
  return (
    <button
      className={`${className} ${down ? "down" : ""}`}
      aria-label="Both footswitches: a tap or a hold"
      title="Both footswitches: click to tap them (the next mode, by default), hold to hold them (the tuner, by default)"
      onPointerDown={() => {
        setDown(true);
        held.current = false;
        timer.current = window.setTimeout(() => {
          held.current = true;
          send("fshold");
        }, 600);
      }}
      onPointerUp={() => release(true)}
      onPointerLeave={() => down && release(false)}
      onKeyDown={(e) => {
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          send("fsboth");
        }
      }}
    >
      <span>
        PRESS BOTH <kbd>\</kbd>
      </span>
    </button>
  );
}

/** The pedal, scaled to the room it has (up to `max` times the demo's size). */
export default function PedalFace({ model, screen, max = 1.5 }: { model: PedalModel; screen: ReactNode; max?: number }) {
  const f = useFwStatus();
  const level = num(f, "level");
  const wrap = useRef<HTMLDivElement>(null);
  const [scale, setScale] = useState(1);
  const tiny = model === "tiny";
  const w = tiny ? TINY_W : BODY_W;
  const h = tiny ? TINY_H : BODY_H;
  useEffect(() => {
    const el = wrap.current;
    if (!el) return;
    // to the width it has, and short enough to see whole in the window (under the top bar and the page's title)
    const fit = () => setScale(Math.max(0.6, Math.min(max, el.clientWidth / w, (window.innerHeight - 250) / h)));
    fit();
    const ro = new ResizeObserver(fit);
    ro.observe(el);
    window.addEventListener("resize", fit);
    return () => {
      ro.disconnect();
      window.removeEventListener("resize", fit);
    };
  }, [w, max]);

  return (
    <div ref={wrap} className="pf-wrap" style={{ height: h * scale }}>
      <div className="pf-stage" style={{ width: w, height: h, transform: `scale(${scale})` }}>
        {!tiny ? (
          <div className="pf-body">
            <div className="pf-bezel">
              <div className="pf-screen">{screen}</div>
            </div>

            <EditKnob x={430} y={92} />
            <div className="pf-label" style={{ left: 430, top: 146 }}>
              EDIT
            </div>
            <div className="pf-keys" style={{ left: 430, top: 161 }}>
              <kbd>←</kbd>
              <kbd>→</kbd>
              <kbd>Enter</kbd>
              <kbd>H</kbd>
            </div>
            <MasterKnob x={540} y={92} level={level} />
            <div className="pf-label" style={{ left: 540, top: 146 }}>
              MASTER
            </div>

            {SMALL.map((b) => (
              <div key={b.action}>
                <div className="pf-label" style={{ left: b.x, top: 190 }}>
                  {b.label}
                </div>
                <Press className="pf-btn pf-small" style={{ left: b.x, top: 214 }} label={b.label} title={b.title} onPress={() => send(b.action)}>
                  {b.key && <span className="pf-cap">{b.key}</span>}
                </Press>
              </div>
            ))}

            {PAIRS.map((p) => (
              <div key={p.label} className="pf-pair" style={{ left: p.x }} aria-hidden>
                <span>{p.label}</span>
              </div>
            ))}

            {MODS.map((m) => {
              const on = (num(f, m.block.on) ?? 0) > 0.5;
              return (
                <div key={m.label}>
                  <div
                    className={`pf-btn pf-mod pf-mod-static`}
                    style={{ left: m.x, top: 300 }}
                    role="img"
                    aria-label={`${m.block.name}: ${on ? "on" : "off"}`}
                    title={`${m.block.name}: ${on ? "on" : "off"} (the remote can't press the block buttons)`}
                  >
                    <i className="pf-led" style={{ opacity: on ? 1 : 0 }} />
                  </div>
                  <div className="pf-label" style={{ left: m.x, top: 332 }}>
                    {m.label}
                  </div>
                </div>
              );
            })}

            {(["fsl", "fsr"] as const).map((id, i) => (
              <div key={id}>
                <div className="pf-ring" style={{ left: i ? 410 : 136, top: 404 }} />
                <Press className="pf-btn pf-fs" style={{ left: i ? 410 : 136, top: 404 }} label={i ? "Right footswitch" : "Left footswitch"} onPress={() => send(id)}>
                  <span className="pf-cap">{i ? "]" : "["}</span>
                </Press>
              </div>
            ))}
            <BothSwitches className="pf-tuner" />
          </div>
        ) : (
          <div className="pf-body pf-tiny">
            <div className="pf-panel" />
            <div className="pf-tiny-screen">{screen}</div>
            <MasterKnob x={76} y={128} level={level} small />
            <svg className="pf-icon" style={{ left: 76, top: 184 }} viewBox="0 0 24 24" aria-hidden>
              <path d="M4 9h4l5-4v14l-5-4H4z" fill="currentColor" />
              <path d="M16 8.5a5 5 0 0 1 0 7M18.5 6a8.5 8.5 0 0 1 0 12" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />
            </svg>
            <EditKnob x={404} y={128} small />
            <svg className="pf-icon" style={{ left: 404, top: 184 }} viewBox="0 0 24 24" aria-hidden>
              <path d="M5 19l1.2-4.6L15.6 5a1.4 1.4 0 0 1 2 0l1.4 1.4a1.4 1.4 0 0 1 0 2L9.6 17.8z" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinejoin="round" />
              <path d="M13.5 7l3.5 3.5" stroke="currentColor" strokeWidth="1.8" />
            </svg>
            <div className="pf-keys pf-keys-dark" style={{ left: 404, top: 206 }}>
              <kbd>←</kbd>
              <kbd>→</kbd>
              <kbd>Enter</kbd>
            </div>
            {(["fsl", "fsr"] as const).map((id, i) => (
              <Press
                key={id}
                className={`pf-btn pf-tiny-fs ${i ? "right" : ""}`}
                style={{ left: i ? 354 : 126, top: 338 }}
                label={i ? "Right footswitch" : "Left footswitch"}
                onPress={() => send(id)}
              >
                <svg viewBox="0 0 48 30" aria-hidden>
                  <path d="M38 5v9a6 6 0 0 1-6 6H10m7-7-7 7 7 7" fill="none" stroke="currentColor" strokeWidth="3" strokeLinecap="round" strokeLinejoin="round" />
                </svg>
                <span className="pf-cap">{i ? "]" : "["}</span>
              </Press>
            ))}
            <BothSwitches className="pf-tiny-both" />
          </div>
        )}
      </div>
    </div>
  );
}
