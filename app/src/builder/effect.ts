// Effect Builder: an effect as it is drawn, and the edits made to it.
import { boxDef, hasBox, toShare, type Setting } from "./boxes";

export interface Box {
  id: string;
  type: string;
  x: number;
  y: number;
  values: Record<string, number>;
  /** A setting moved by a wire: where 0 % and 100 % of the wire put it. */
  ranges: Record<string, [number, number]>;
  mode: number;
  /** NOTES: 0 off. */
  sync: number;
  /** A knob's name on the pedal. */
  name?: string;
}
/** From a box's output to a box's input, or to one of its settings (a control wire). */
export interface Wire {
  from: string;
  out: string;
  to: string;
  in: string;
}
export type Kind = 0 | 1 | 2 | 3;
/** The pedal's blocks an effect can be for (osfx_abi.h kinds). */
export const KINDS: { kind: Kind; name: string }[] = [{ kind: 0, name: "OD/FX" }, { kind: 1, name: "Mod" }, { kind: 2, name: "Delay" }, { kind: 3, name: "Reverb" }];
export interface Effect {
  format: "open-stomp-effect";
  v: 1;
  /** The module's id on the pedal: installing the same one again replaces it. */
  id: string;
  name: string;
  author: string;
  version: number;
  kind: Kind;
  /** Off lets it ring out: the pedal adds the dry signal itself. */
  tails: boolean;
  boxes: Box[];
  wires: Wire[];
}

export const newId = () => `my.${Array.from(crypto.getRandomValues(new Uint8Array(8)), (b) => (b % 36).toString(36)).join("")}`;
export const isControl = (type: string) => !!boxDef(type).control;

export function makeBox(type: string, id: string, x: number, y: number): Box {
  const d = boxDef(type);
  return { id, type, x, y, values: Object.fromEntries(d.settings.map((s) => [s.id, s.def])), ranges: {}, mode: 0, sync: 0, ...(type === "knob" ? { name: "Knob" } : {}) };
}
export const freeId = (e: Effect) => {
  let n = e.boxes.length + 1;
  while (e.boxes.some((b) => b.id === `b${n}`)) n++;
  return `b${n}`;
};
export const settingOf = (b: Box, id: string): Setting | undefined => boxDef(b.type).settings.find((s) => s.id === id);
export const rangeOf = (b: Box, s: Setting): [number, number] => b.ranges[s.id] ?? [s.lo, s.hi];

/** Whether an output may go to an input or setting: audio to an input, a control value to a setting. */
export function canWire(e: Effect, w: Wire): boolean {
  const a = e.boxes.find((b) => b.id === w.from), b = e.boxes.find((x) => x.id === w.to);
  if (!a || !b || !boxDef(a.type).outs.some((p) => p.id === w.out)) return false;
  if (!isControl(a.type)) return boxDef(b.type).ins.some((p) => p.id === w.in);
  return b.type !== "knob" && a.id !== b.id && !!settingOf(b, w.in);
}
/** One wire per input: a new one takes the old one's place. */
export const addWire = (e: Effect, w: Wire): Effect =>
  canWire(e, w) ? { ...e, wires: [...e.wires.filter((x) => x.to !== w.to || x.in !== w.in), w] } : e;
export const removeBoxes = (e: Effect, ids: Set<string>): Effect => ({
  ...e,
  boxes: e.boxes.filter((b) => !ids.has(b.id) || b.type === "input" || b.type === "output"),
  wires: e.wires.filter((w) => !gone(e, ids, w.from) && !gone(e, ids, w.to)),
});
const gone = (e: Effect, ids: Set<string>, id: string) => ids.has(id) && !["input", "output"].includes(e.boxes.find((b) => b.id === id)?.type ?? "");
export const editBox = (e: Effect, id: string, f: (b: Box) => Box): Effect => ({ ...e, boxes: e.boxes.map((b) => (b.id === id ? f(b) : b)) });

export function emptyEffect(): Effect {
  return {
    format: "open-stomp-effect", v: 1, id: newId(), name: "New Effect", author: "", version: 1, kind: 1, tails: false,
    boxes: [makeBox("input", "in", 40, 160), makeBox("output", "out", 760, 160)],
    wires: [{ from: "in", out: "l", to: "out", in: "l" }],
  };
}

/** A saved or shared effect, checked: whatever doesn't belong in one is left out. Throws if it isn't one. */
export function readEffect(text: string): Effect {
  let j: Partial<Effect>;
  try {
    j = JSON.parse(text);
  } catch {
    throw new Error("this isn't an Effect Builder file");
  }
  if (j?.format !== "open-stomp-effect" || !Array.isArray(j.boxes) || !Array.isArray(j.wires)) throw new Error("this isn't an Effect Builder file");
  if (j.v !== 1) throw new Error("this file was made with a newer Manager");
  const num = (v: unknown, or: number) => (typeof v === "number" && Number.isFinite(v) ? v : or);
  const str = (v: unknown, n: number) => (typeof v === "string" ? v.slice(0, n) : "");
  const seen = new Set<string>();
  const boxes: Box[] = [];
  for (const b of j.boxes.slice(0, 200)) {
    if (!b || !hasBox(b.type) || typeof b.id !== "string" || seen.has(b.id)) continue;
    seen.add(b.id);
    const d = boxDef(b.type), made = makeBox(b.type, b.id, num(b.x, 0), num(b.y, 0));
    for (const s of d.settings) {
      const clamp = (v: number) => Math.min(s.hi, Math.max(s.lo, v));
      made.values[s.id] = clamp(num(b.values?.[s.id], s.def));
      const r = b.ranges?.[s.id];
      if (Array.isArray(r)) made.ranges[s.id] = [clamp(num(r[0], s.lo)), clamp(num(r[1], s.hi))];
    }
    made.mode = Math.min((d.modes?.length ?? 1) - 1, Math.max(0, Math.round(num(b.mode, 0))));
    made.sync = d.sync ? Math.min(9, Math.max(0, Math.round(num(b.sync, 0)))) : 0;
    if (b.type === "knob") made.name = str(b.name, 15) || "Knob";
    boxes.push(made);
  }
  for (const [t, x] of [["input", 40], ["output", 760]] as const) if (!boxes.some((b) => b.type === t)) boxes.push(makeBox(t, seen.has(t) ? `${t}-box` : t, x, 160));
  const kind = [0, 1, 2, 3].includes(j.kind as number) ? (j.kind as Kind) : 1;
  let e: Effect = {
    format: "open-stomp-effect", v: 1, id: /^[a-z0-9][a-z0-9._-]{0,23}$/.test(j.id ?? "") ? j.id! : newId(), name: str(j.name, 23) || "New Effect",
    author: str(j.author, 15), version: Math.min(65535, Math.max(1, Math.round(num(j.version, 1)))), kind, tails: j.tails === true, boxes, wires: [],
  };
  for (const w of j.wires.slice(0, 400)) if (w) e = addWire(e, { from: String(w.from), out: String(w.out), to: String(w.to), in: String(w.in) });
  return e;
}
/** What a knob shows when it drives exactly one setting: that setting. */
export function knobTarget(e: Effect, id: string): { box: Box; setting: Setting } | null {
  const to = e.wires.filter((w) => w.from === id);
  if (to.length !== 1) return null;
  const box = e.boxes.find((b) => b.id === to[0].to), setting = box && settingOf(box, to[0].in);
  if (!box || !setting || box.type === "math" || (box.sync && boxDef(box.type).sync === setting.id)) return null;
  const [a, b] = rangeOf(box, setting);
  return a === b ? null : { box, setting };
}
export { toShare };
