// Effect Builder: the drawing: boxes, the wires between them, and moving, zooming, wiring and selecting. Every box part has
// a fixed height (the same numbers as Builder.css), so where a wire ends is worked out, not measured.
import { useEffect, useLayoutEffect, useRef, useState, type PointerEvent as Pointer } from "react";
import { ArrowsOutIcon, MagnifyingGlassIcon, MinusIcon, PlusIcon, XIcon } from "@phosphor-icons/react";
import { boxDef, BOXES, fromShare, GROUPS, NOTES, toShare, valueText, type BoxDef, type Setting } from "./boxes";
import { addWire, canWire, editBox, freeId, isControl, knobTarget, makeBox, rangeOf, removeBoxes, type Box, type Effect, type Wire } from "./effect";
import type { Problem } from "./compile";
import { edit, getBuilder, redo, select, undo, useBuilder } from "./store";

export const BOX_W = 232;
const HEAD = 34, PORT = 26, FIELD = 34, SETTING = 46, PAD = 6, GRID = 10;

interface End {
  id: string;
  port: string;
  out: boolean;
}
interface View {
  x: number;
  y: number;
  z: number;
}

const fields = (b: Box, d: BoxDef) => (b.type === "knob" ? 1 : 0) + (d.modes ? 1 : 0) + (d.sync ? 1 : 0);
const portRows = (d: BoxDef) => (d.control && d.outs.length && !d.ins.length ? 1 : Math.max(d.ins.length, d.outs.length));
const settingsTop = (b: Box, d: BoxDef) => HEAD + PAD + portRows(d) * PORT + fields(b, d) * FIELD;
const shown = (b: Box, d: BoxDef) => d.settings.filter((s) => !(b.sync && d.sync === s.id) && !(b.type === "math" && s.id === "blend" && b.mode !== 2));
export const heightOf = (b: Box) => {
  const d = boxDef(b.type);
  return settingsTop(b, d) + shown(b, d).length * SETTING + PAD;
};
/** Where a wire meets a box (null: that setting isn't shown now). */
function spot(b: Box, port: string, out: boolean): { x: number; y: number } | null {
  const d = boxDef(b.type), list = out ? d.outs : d.ins, i = list.findIndex((p) => p.id === port);
  if (i >= 0) return { x: b.x + (out ? BOX_W : 0), y: b.y + HEAD + PAD + i * PORT + PORT / 2 };
  const s = shown(b, d).findIndex((x) => x.id === port);
  return s < 0 ? null : { x: b.x, y: b.y + settingsTop(b, d) + s * SETTING + 14 };
}
/** `under`: for a wire back to a box on the left: the lower edge of both boxes, which it goes round. */
const curve = (a: { x: number; y: number }, b: { x: number; y: number }, under?: number) => {
  if (under != null && b.x < a.x) {
    const y = under + 16, l = b.x - 22, r = a.x + 22;
    return `M${a.x},${a.y} C${r},${a.y} ${r},${a.y} ${r},${a.y + 20} L${r},${y - 14} Q${r},${y} ${r - 14},${y} L${l + 14},${y} Q${l},${y} ${l},${y - 14} L${l},${b.y + 20} C${l},${b.y} ${l},${b.y} ${b.x},${b.y}`;
  }
  const r = Math.max(40, Math.min(160, Math.abs(b.x - a.x) / 2 + (b.x < a.x ? 60 : 0)));
  return `M${a.x},${a.y} C${a.x + r},${a.y} ${b.x - r},${b.y} ${b.x},${b.y}`;
};
const wireKey = (w: Wire) => `${w.to}.${w.in}`;
const wireOf = (a: End, b: End): Wire => (a.out ? { from: a.id, out: a.port, to: b.id, in: b.port } : { from: b.id, out: b.port, to: a.id, in: a.port });

/** A box added at a place, wired to the end a wire was pulled from. */
function addBox(type: string, x: number, y: number, from: End | null) {
  edit((e) => {
    const id = freeId(e), b = makeBox(type, id, Math.round(x / GRID) * GRID, Math.round(y / GRID) * GRID), d = boxDef(type);
    if (type === "knob" && from) {
      const t = e.boxes.find((k) => k.id === from.id), s = t && boxDef(t.type).settings.find((k) => k.id === from.port);
      if (s) b.name = s.name.slice(0, 15);
    }
    const next = { ...e, boxes: [...e.boxes, b] };
    if (!from) return next;
    const ports = from.out ? [...d.ins, ...d.settings].map((p) => ({ id, port: p.id, out: false })) : d.outs.map((p) => ({ id, port: p.id, out: true }));
    const w = ports.map((p) => wireOf(from, p)).find((p) => canWire(next, p));
    return w ? addWire(next, w) : next;
  });
  const boxes = getBuilder().effect.boxes;
  select([boxes[boxes.length - 1].id]);
}

export default function Canvas({ problems }: { problems: Problem[] }) {
  const effect = useBuilder((s) => s.effect), chosen = useBuilder((s) => s.boxes), wireChosen = useBuilder((s) => s.wire);
  const area = useRef<HTMLDivElement>(null);
  const [view, setView] = useState<View>({ x: 0, y: 0, z: 1 });
  const now = useRef(view);
  now.current = view;
  // a wire being pulled: from where, and the pointer; stuck: started with a click, and ends with one
  const [pull, setPull] = useState<{ end: End; x: number; y: number; stuck: boolean } | null>(null);
  const [frame, setFrame] = useState<{ x: number; y: number; w: number; h: number } | null>(null);
  const [menu, setMenu] = useState<{ x: number; y: number; from: End | null } | null>(null);
  const bad = new Map(problems.filter((p) => p.box).map((p) => [p.box!, p.text]));

  const at = (e: { clientX: number; clientY: number }) => {
    const r = area.current!.getBoundingClientRect(), v = now.current;
    return { x: (e.clientX - r.left - v.x) / v.z, y: (e.clientY - r.top - v.y) / v.z };
  };
  const fit = () => {
    const el = area.current, { boxes } = getBuilder().effect;
    if (!el || !boxes.length) return;
    const l = Math.min(...boxes.map((b) => b.x)), t = Math.min(...boxes.map((b) => b.y));
    const w = Math.max(...boxes.map((b) => b.x + BOX_W)) - l, h = Math.max(...boxes.map((b) => b.y + heightOf(b))) - t;
    const z = Math.max(0.35, Math.min(1, (el.clientWidth - 60) / w, (el.clientHeight - 60) / h));
    setView({ z, x: (el.clientWidth - w * z) / 2 - l * z, y: Math.max(30, (el.clientHeight - h * z) / 2) - t * z });
  };
  useLayoutEffect(fit, [effect.id]);
  const zoom = (f: number, cx?: number, cy?: number) =>
    setView((v) => {
      const el = area.current!, z = Math.min(2, Math.max(0.25, v.z * f)), x = cx ?? el.clientWidth / 2, y = cy ?? el.clientHeight / 2;
      return { z, x: x - ((x - v.x) * z) / v.z, y: y - ((y - v.y) * z) / v.z };
    });
  useEffect(() => {
    const el = area.current!;
    const wheel = (e: WheelEvent) => {
      e.preventDefault();
      if (e.ctrlKey || e.metaKey) {
        const r = el.getBoundingClientRect();
        zoom(Math.exp(-Math.max(-40, Math.min(40, e.deltaY)) * 0.01), e.clientX - r.left, e.clientY - r.top);
      } else setView((v) => ({ ...v, x: v.x - (e.shiftKey && !e.deltaX ? e.deltaY : e.deltaX), y: v.y - (e.shiftKey && !e.deltaX ? 0 : e.deltaY) }));
    };
    el.addEventListener("wheel", wheel, { passive: false }); // (React's own wheel handlers can't stop the page's zoom)
    return () => el.removeEventListener("wheel", wheel);
  }, []);

  // keys, while no field or dialog has them
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement;
      if (document.querySelector(".modal") || t.closest?.("input:not([type=range]), select, textarea, .eb-menu")) return;
      const s = getBuilder(), mod = e.ctrlKey || e.metaKey, k = e.key.toLowerCase();
      if (mod && k === "z") e.shiftKey ? redo() : undo();
      else if (mod && k === "y") redo();
      else if (mod && k === "d") duplicate();
      else if (mod && k === "a") select(s.effect.boxes.map((b) => b.id));
      else if (e.key === "Delete" || e.key === "Backspace") {
        if (s.wire) edit((x) => ({ ...x, wires: x.wires.filter((w) => wireKey(w) !== s.wire) }));
        else if (s.boxes.size) edit((x) => removeBoxes(x, new Set(s.boxes)));
        else return;
        select([]);
      } else if (e.key === "Escape") {
        setPull(null);
        select([]);
      } else return;
      e.preventDefault();
    };
    document.addEventListener("keydown", key);
    return () => document.removeEventListener("keydown", key);
  }, []);

  /** Follow the pointer until it is let go. */
  const follow = (e: Pointer, move: (e: PointerEvent) => void, end?: (e: PointerEvent) => void) => {
    const stop = (u: PointerEvent) => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", stop);
      window.removeEventListener("pointercancel", stop);
      end?.(u);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", stop);
    window.addEventListener("pointercancel", stop);
    e.stopPropagation();
  };

  const onBack = (e: Pointer) => {
    if (e.button === 2) return;
    (document.activeElement as HTMLElement | null)?.blur?.();
    setMenu(null);
    if (pull) {
      const p = at(e);
      setPull(null);
      return setMenu({ ...p, from: pull.end });
    }
    if (e.shiftKey) {
      const a = at(e);
      return follow(e, (m) => {
        const b = at(m), f = { x: Math.min(a.x, b.x), y: Math.min(a.y, b.y), w: Math.abs(a.x - b.x), h: Math.abs(a.y - b.y) };
        setFrame(f);
        select(getBuilder().effect.boxes.filter((o) => o.x < f.x + f.w && o.x + BOX_W > f.x && o.y < f.y + f.h && o.y + heightOf(o) > f.y).map((o) => o.id));
      }, () => setFrame(null));
    }
    const v = now.current, x = e.clientX, y = e.clientY;
    let moved = false;
    follow(e, (m) => {
      moved ||= Math.hypot(m.clientX - x, m.clientY - y) > 3;
      if (moved) setView({ ...v, x: v.x + m.clientX - x, y: v.y + m.clientY - y });
    }, () => !moved && select([]));
  };
  const onHead = (e: Pointer, id: string) => {
    if (e.button !== 0) return;
    const s = getBuilder(), add = e.shiftKey || e.metaKey || e.ctrlKey;
    if (add) return e.stopPropagation(), select(s.boxes.has(id) ? [...s.boxes].filter((x) => x !== id) : [...s.boxes, id]);
    const ids = s.boxes.has(id) ? s.boxes : new Set([id]);
    if (!s.boxes.has(id)) select([id]);
    const a = at(e), was = new Map(s.effect.boxes.filter((b) => ids.has(b.id)).map((b) => [b.id, b])), tag = `move${performance.now()}`;
    let moved = false;
    follow(e, (m) => {
      const p = at(m), dx = Math.round((p.x - a.x) / GRID) * GRID, dy = Math.round((p.y - a.y) / GRID) * GRID;
      if (!moved && !dx && !dy) return;
      moved = true;
      edit((x) => ({ ...x, boxes: x.boxes.map((b) => (was.has(b.id) ? { ...b, x: was.get(b.id)!.x + dx, y: was.get(b.id)!.y + dy } : b)) }), tag);
    }, () => !moved && select([id]));
  };
  const connect = (a: End, b: End) => {
    if (a.out === b.out) return false;
    const w = wireOf(a, b);
    if (!canWire(getBuilder().effect, w)) return false;
    edit((e) => addWire(e, w));
    return true;
  };
  const endAt = (x: number, y: number): End | "back" | null => {
    const el = document.elementFromPoint(x, y)?.closest<HTMLElement>("[data-port], .eb-box");
    if (!el) return area.current!.contains(document.elementFromPoint(x, y)) ? "back" : null;
    if (el.dataset.port) return { id: el.dataset.box!, port: el.dataset.port, out: el.dataset.out === "1" };
    // (let go on a box, not on a port: its first free input that takes this wire)
    return { id: el.dataset.box!, port: "", out: false };
  };
  const drop = (end: End, x: number, y: number) => {
    const to = endAt(x, y);
    if (to === "back") {
      const p = at({ clientX: x, clientY: y });
      setMenu({ ...p, from: end });
    } else if (to && to.port) connect(end, to);
    else if (to && to.id !== end.id) {
      const e = getBuilder().effect, b = e.boxes.find((o) => o.id === to.id)!, d = boxDef(b.type);
      const ports = end.out ? [...d.ins, ...shown(b, d)].map((p) => ({ id: b.id, port: p.id, out: false })) : d.outs.map((p) => ({ id: b.id, port: p.id, out: true }));
      const free = ports.filter((p) => p.out !== end.out && canWire(e, wireOf(end, p)));
      const p = free.find((o) => o.out || !e.wires.some((w) => w.to === o.id && w.in === o.port)) ?? (free.length === 1 ? free[0] : undefined);
      if (p) connect(end, p);
    }
  };
  const onPort = (e: Pointer, end: End) => {
    if (e.button !== 0) return;
    e.stopPropagation();
    setMenu(null);
    if (pull?.stuck) {
      connect(pull.end, end);
      return setPull(null);
    }
    // pulled off an input: the wire that was there moves along
    const old = end.out ? undefined : getBuilder().effect.wires.find((w) => w.to === end.id && w.in === end.port);
    const x = e.clientX, y = e.clientY, p = at(e);
    let from = end, moved = false;
    setPull({ end, ...p, stuck: false });
    follow(e, (m) => {
      if (!moved && Math.hypot(m.clientX - x, m.clientY - y) < 5) return;
      if (!moved && old) {
        from = { id: old.from, port: old.out, out: true };
        edit((f) => ({ ...f, wires: f.wires.filter((w) => w !== old) }));
      }
      moved = true;
      setPull({ end: from, ...at(m), stuck: false });
    }, (u) => {
      if (!moved) return setPull({ end, ...p, stuck: true });
      setPull(null);
      drop(from, u.clientX, u.clientY);
    });
  };
  const stuck = pull?.stuck;
  useEffect(() => {
    if (!stuck) return;
    const move = (m: PointerEvent) => setPull((p) => p && { ...p, ...at(m) });
    window.addEventListener("pointermove", move);
    return () => window.removeEventListener("pointermove", move);
  }, [stuck]);

  const find = (id: string) => effect.boxes.find((b) => b.id === id);
  const start = pull && find(pull.end.id) && spot(find(pull.end.id)!, pull.end.port, pull.end.out);
  return (
    <div
      ref={area}
      className={`eb-canvas ${pull ? "is-wiring" : ""}`}
      style={{ backgroundPosition: `${view.x}px ${view.y}px`, backgroundSize: `${20 * view.z}px ${20 * view.z}px` }}
      onPointerDown={onBack}
      onContextMenu={(e) => {
        e.preventDefault();
        if (!(e.target as Element).closest(".eb-box, .eb-menu")) setMenu({ ...at(e), from: null });
      }}
      onDragOver={(e) => e.dataTransfer.types.includes("application/x-box") && e.preventDefault()}
      onDrop={(e) => {
        const type = e.dataTransfer.getData("application/x-box"), p = at(e);
        if (type) addBox(type, p.x - BOX_W / 2, p.y - HEAD / 2, null);
      }}
    >
      <div className="eb-world" style={{ transform: `translate(${view.x}px, ${view.y}px) scale(${view.z})` }}>
        <svg className="eb-wires" aria-hidden>
          {effect.wires.map((w) => {
            const a = find(w.from), b = find(w.to), p = a && spot(a, w.out, true), q = b && spot(b, w.in, false);
            if (!a || !p || !q) return null;
            const d = curve(p, q, Math.abs(a.y - b.y) < 120 ? Math.max(a.y + heightOf(a), b.y + heightOf(b)) : undefined), k = wireKey(w);
            return (
              <g key={k} className={`eb-wire ${isControl(a.type) ? "is-control" : ""} ${wireChosen === k ? "is-chosen" : ""}`} onPointerDown={(e) => (e.stopPropagation(), select([], k))}>
                <path className="eb-wire-hit" d={d} />
                <path className="eb-wire-line" d={d} />
              </g>
            );
          })}
          {pull && start && <path className={`eb-wire-pull ${pull.end.out ? (isControl(find(pull.end.id)!.type) ? "is-control" : "") : boxDef(find(pull.end.id)!.type).ins.some((p) => p.id === pull.end.port) ? "" : "is-control"}`} d={pull.end.out ? curve(start, pull) : curve(pull, start)} />}
        </svg>
        {effect.boxes.map((b) => (
          <BoxView key={b.id} e={effect} b={b} chosen={chosen.has(b.id)} problem={bad.get(b.id)} pull={pull?.end ?? null} onHead={onHead} onPort={onPort} onKeyPort={(end) => {
            if (pull) {
              connect(pull.end, end);
              setPull(null);
            } else {
              const p = spot(b, end.port, end.out)!;
              setPull({ end, ...p, stuck: true });
            }
          }} />
        ))}
        {frame && <div className="eb-frame" style={{ left: frame.x, top: frame.y, width: frame.w, height: frame.h }} />}
      </div>
      {menu && <AddMenu x={menu.x * view.z + view.x} y={menu.y * view.z + view.y} from={menu.from} e={effect} area={area.current!} onClose={() => setMenu(null)} onAdd={(type) => {
        addBox(type, menu.from && !menu.from.out ? menu.x - BOX_W : menu.x, menu.y - HEAD, menu.from);
        setMenu(null);
      }} />}
      <div className="eb-zoom" onPointerDown={(e) => e.stopPropagation()}>
        <button className="icon-button" title="Zoom Out" aria-label="Zoom Out" onClick={() => zoom(1 / 1.2)}><MinusIcon size={15} /></button>
        <button className="eb-zoom-value" title="Back to 100%" onClick={() => zoom(1 / view.z)}>{Math.round(view.z * 100)}%</button>
        <button className="icon-button" title="Zoom In" aria-label="Zoom In" onClick={() => zoom(1.2)}><PlusIcon size={15} /></button>
        <button className="icon-button" title="Show Everything" aria-label="Show Everything" onClick={fit}><ArrowsOutIcon size={16} /></button>
      </div>
    </div>
  );
}

function duplicate() {
  const s = getBuilder(), ids = new Map<string, string>();
  edit((e) => {
    let next = e;
    for (const b of e.boxes) if (s.boxes.has(b.id) && b.type !== "input" && b.type !== "output") {
      const id = freeId(next);
      ids.set(b.id, id);
      next = { ...next, boxes: [...next.boxes, { ...b, id, x: b.x + 30, y: b.y + 30 }] };
    }
    // (the wires between them, and those that come in from elsewhere)
    for (const w of e.wires) if (ids.has(w.to)) next = addWire(next, { ...w, to: ids.get(w.to)!, from: ids.get(w.from) ?? w.from });
    return next;
  });
  if (ids.size) select(ids.values());
}

/** The list of boxes: at the side (add to the middle, or drag), and where a wire is let go. */
export function BoxList({ query, allowed, onAdd, drag }: { query: string; allowed?: (d: BoxDef) => boolean; onAdd: (type: string) => void; drag?: boolean }) {
  const q = query.trim().toLowerCase();
  const list = BOXES.filter((d) => d.type !== "input" && d.type !== "output" && (!allowed || allowed(d)) && (!q || `${d.title} ${d.help} ${d.group}`.toLowerCase().includes(q)));
  if (!list.length) return <p className="eb-none">No box fits.</p>;
  return (
    <>
      {GROUPS.filter((g) => list.some((d) => d.group === g)).map((g) => (
        <div key={g} className="eb-group" data-group={g}>
          <h3>{g}</h3>
          {list.filter((d) => d.group === g).map((d) => (
            <button key={d.type} title={d.help} draggable={drag} onDragStart={(e) => (e.dataTransfer.setData("application/x-box", d.type), (e.dataTransfer.effectAllowed = "copy"))} onClick={() => onAdd(d.type)}>
              <span className="eb-dot" aria-hidden />
              {d.title}
            </button>
          ))}
        </div>
      ))}
    </>
  );
}
/** From the side list: beside the last box, or in a free place under the drawing. */
export function addFromList(type: string) {
  const { effect, boxes } = getBuilder(), near = effect.boxes.find((b) => boxes.has(b.id));
  let x = near ? near.x + BOX_W + 40 : 300, y = near ? near.y : 40;
  const hits = () => effect.boxes.some((b) => Math.abs(b.x - x) < BOX_W + 10 && y < b.y + heightOf(b) + 10 && y + 150 > b.y);
  while (hits()) y += 40;
  addBox(type, x, y, null);
}

function AddMenu({ x, y, from, e, area, onAdd, onClose }: { x: number; y: number; from: End | null; e: Effect; area: HTMLElement; onAdd: (type: string) => void; onClose: () => void }) {
  const [query, setQuery] = useState("");
  const box = useRef<HTMLDivElement>(null);
  const source = from && e.boxes.find((b) => b.id === from.id);
  const audioIn = source && !from!.out && boxDef(source.type).ins.some((p) => p.id === from!.port);
  const allowed = (d: BoxDef) => !source || (from!.out ? (isControl(source.type) ? d.settings.length > 0 && d.type !== "knob" : d.ins.length > 0) : audioIn ? !d.control && d.outs.length > 0 : !!d.control);
  return (
    <div ref={box} className="eb-menu" role="dialog" aria-label="Add a Box" style={{ left: Math.max(8, Math.min(x, area.clientWidth - 236)), top: Math.max(8, Math.min(y, area.clientHeight - 340)) }} onPointerDown={(p) => p.stopPropagation()} onWheel={(w) => w.stopPropagation()}
      onKeyDown={(k) => {
        if (k.key === "Escape") onClose();
        else if (k.key === "Enter" && k.target instanceof HTMLInputElement) box.current?.querySelector<HTMLButtonElement>(".eb-group button")?.click();
      }}>
      <label className="eb-search">
        <MagnifyingGlassIcon size={14} aria-hidden />
        <input autoFocus value={query} placeholder="Add a box" aria-label="Search boxes" onChange={(c) => setQuery(c.target.value)} />
      </label>
      <div className="eb-menu-list">
        <BoxList query={query} allowed={allowed} onAdd={onAdd} />
      </div>
    </div>
  );
}

function BoxView({ e, b, chosen, problem, pull, onHead, onPort, onKeyPort }: {
  e: Effect; b: Box; chosen: boolean; problem?: string; pull: End | null;
  onHead: (p: Pointer, id: string) => void; onPort: (p: Pointer, end: End) => void; onKeyPort: (end: End) => void;
}) {
  const d = boxDef(b.type), rows = portRows(d), fixed = b.type === "input" || b.type === "output";
  const change = (f: (b: Box) => Box, tag = "") => edit((x) => editBox(x, b.id, f), tag && `${b.id}.${tag}`);
  const wireIn = (port: string) => e.wires.find((w) => w.to === b.id && w.in === port);
  const port = (id: string, name: string, out: boolean) => {
    const end: End = { id: b.id, port: id, out }, used = out ? e.wires.some((w) => w.from === b.id && w.out === id) : !!wireIn(id);
    const control = out ? !!d.control : !d.ins.some((p) => p.id === id);
    const fits = pull != null && pull.out !== out && canWire(e, wireOf(pull, end));
    return (
      <button className={`eb-port ${out ? "is-out" : ""} ${control ? "is-control" : ""} ${used ? "is-used" : ""} ${fits ? "is-fit" : ""}`} data-port={id} data-box={b.id} data-out={out ? 1 : 0}
        aria-label={`${d.title}, ${name}: ${out ? "output" : "input"}${used ? ", wired" : ""}`} title={`${name}: pull a wire ${out ? "from" : "to"} here`} onPointerDown={(p) => onPort(p, end)}
        onClick={(c) => c.detail === 0 && onKeyPort(end)} />
    );
  };
  const target = b.type === "knob" ? knobTarget(e, b.id) : null;
  return (
    <section className={`eb-box ${chosen ? "is-chosen" : ""} ${problem ? "is-bad" : ""}`} data-group={d.group} data-box={b.id} aria-label={b.name ?? d.title} style={{ left: b.x, top: b.y, width: BOX_W, height: heightOf(b) }}
      onPointerDown={(p) => (p.stopPropagation(), !(p.target as Element).closest(".eb-box-head") && !chosen && select([b.id]))}>
      <header className="eb-box-head" title={problem ?? d.help} onPointerDown={(p) => onHead(p, b.id)}>
        <span>{d.title}</span>
        {!fixed && (
          <button title="Remove" aria-label={`Remove ${d.title}`} onPointerDown={(p) => p.stopPropagation()} onClick={() => edit((x) => removeBoxes(x, new Set([b.id])))}>
            <XIcon size={13} weight="bold" />
          </button>
        )}
      </header>
      <div className="eb-ports" style={{ height: rows * PORT }}>
        {Array.from({ length: rows }, (_, i) => (
          <div key={i} className="eb-port-row">
            {d.ins[i] ? <span className="eb-in">{port(d.ins[i].id, d.ins[i].name, false)}{d.ins[i].name}</span> : <span />}
            {d.outs[i] && <span className="eb-out">{d.outs[i].name}{port(d.outs[i].id, d.outs[i].name, true)}</span>}
          </div>
        ))}
      </div>
      {b.type === "knob" && (
        <label className="eb-field">
          <span>Name</span>
          <input value={b.name ?? ""} maxLength={15} onChange={(c) => change((x) => ({ ...x, name: c.target.value }), "name")} />
        </label>
      )}
      {d.modes && (
        <label className="eb-field">
          <span>{d.modeName}</span>
          <select value={b.mode} onChange={(c) => change((x) => ({ ...x, mode: Number(c.target.value) }))}>
            {d.modes.map((m, i) => <option key={m} value={i}>{m}</option>)}
          </select>
        </label>
      )}
      {d.sync && (
        <label className="eb-field" title="Set by the pedal's tempo (tap or MIDI clock)">
          <span>Tempo Sync</span>
          <select value={b.sync} onChange={(c) => change((x) => ({ ...x, sync: Number(c.target.value) }))}>
            {NOTES.map((m, i) => <option key={m} value={i}>{m}</option>)}
          </select>
        </label>
      )}
      {shown(b, d).map((s) => {
        const wired = !!wireIn(s.id);
        if (target) {
          // a knob that drives one setting shows, and is set in, that setting's values
          const [lo, hi] = rangeOf(target.box, target.setting), t = target.setting;
          return <SettingRow key={s.id} s={{ ...t, name: "Default" }} text={(v) => valueText(t, fromShare(v, lo, hi, t.log))} parse={(v) => Math.min(1, Math.max(0, toShare(v, lo, hi, t.log)))} share={b.values.value} onChange={(v) => change((x) => ({ ...x, values: { value: v } }), "value")} />;
        }
        const put = (v: number) => change((x) => ({ ...x, values: { ...x.values, [s.id]: v } }), s.id);
        const [from, to] = rangeOf(b, s);
        return (
          <div key={s.id} className="eb-setting-wrap">
            {b.type !== "knob" && port(s.id, s.name, false)}
            {wired ? (
              <RangeRow s={s} from={from} to={to} onChange={(r) => change((x) => ({ ...x, ranges: { ...x.ranges, [s.id]: r } }), `${s.id}.range`)} />
            ) : (
              <SettingRow s={s} text={(v) => valueText(s, fromShare(v, s.lo, s.hi, s.log))} parse={(v) => Math.min(1, Math.max(0, toShare(v, s.lo, s.hi, s.log)))} share={toShare(b.values[s.id], s.lo, s.hi, s.log)} onChange={(v) => put(fromShare(v, s.lo, s.hi, s.log))} />
            )}
          </div>
        );
      })}
    </section>
  );
}

/** "1.2 kHz", "50 %", "-6": as this setting's own number. */
function parseValue(text: string, s: Setting): number | null {
  const m = text.trim().replace(",", ".").match(/^([+-]?\d*\.?\d+)\s*(k?)([a-z%:]*)/i);
  if (!m) return null;
  let v = Number(m[1]);
  if (m[2]) v *= 1000;
  if (s.unit === "ms" && /^s/i.test(m[3]) && !/^st/i.test(m[3])) v *= 1000;
  return s.unit === "percent" ? v / 100 : v;
}
function ValueField({ s, text, onValue }: { s: Setting; text: string; onValue: (v: number) => void }) {
  const [typed, setTyped] = useState<string | null>(null);
  const done = () => {
    const v = typed != null && typed !== text ? parseValue(typed, s) : null;
    if (v != null) onValue(v);
    setTyped(null);
  };
  return <input className="eb-value" aria-label={`${s.name}, type a value`} value={typed ?? text} onFocus={(e) => (setTyped(text), e.target.select())} onChange={(e) => setTyped(e.target.value)} onBlur={done}
    onKeyDown={(e) => {
      if (e.key === "Enter") e.currentTarget.blur();
      if (e.key === "Escape") (setTyped(null), e.stopPropagation());
    }} />;
}
const Track = ({ share, label, text, onChange }: { share: number; label: string; text: string; onChange: (v: number) => void }) => (
  <input type="range" min={0} max={1} step={0.005} value={share} aria-label={label} aria-valuetext={text} style={{ "--at": `${share * 100}%` } as React.CSSProperties} onChange={(e) => onChange(Number(e.target.value))} />
);
function SettingRow({ s, share, text, parse, onChange }: { s: Setting; share: number; text: (share: number) => string; parse: (v: number) => number; onChange: (share: number) => void }) {
  return (
    <div className="eb-setting">
      <div>
        <span>{s.name}</span>
        <ValueField s={s} text={text(share)} onValue={(v) => onChange(parse(v))} />
      </div>
      <Track share={share} label={s.name} text={text(share)} onChange={onChange} />
    </div>
  );
}
/** A setting moved by a wire: where the wire's 0 % and 100 % put it. */
function RangeRow({ s, from, to, onChange }: { s: Setting; from: number; to: number; onChange: (r: [number, number]) => void }) {
  const clamp = (v: number) => Math.min(s.hi, Math.max(s.lo, v)), share = (v: number) => toShare(v, s.lo, s.hi, s.log), value = (v: number) => fromShare(v, s.lo, s.hi, s.log);
  return (
    <div className="eb-setting is-wired" title="Moved by the wire: the left slider is where 0 % puts it, the right one 100 %">
      <div>
        <span>{s.name}</span>
        <ValueField s={{ ...s, name: `${s.name} at 0 %` }} text={valueText(s, from)} onValue={(v) => onChange([clamp(v), to])} />
        <i aria-hidden>to</i>
        <ValueField s={{ ...s, name: `${s.name} at 100 %` }} text={valueText(s, to)} onValue={(v) => onChange([from, clamp(v)])} />
      </div>
      <div>
        <Track share={share(from)} label={`${s.name} at 0 %`} text={valueText(s, from)} onChange={(v) => onChange([value(v), to])} />
        <Track share={share(to)} label={`${s.name} at 100 %`} text={valueText(s, to)} onChange={(v) => onChange([from, value(v)])} />
      </div>
    </div>
  );
}
