// Effect Builder: a drawn effect as the player's program (open-stomp-firmware: firmware/sdk/graph/program.h), and as a
// module file: a copy of player.osfx with the program, the name, the knobs and the memory it needs written in.
import { boxDef, fromShare, OP, toShare, UNIT, type Setting } from "./boxes";
import { knobTarget, rangeOf, type Box, type Effect } from "./effect";

const MAGIC = 0x4752504f, VERSION = 1, MAX_OPS = 40, MAX_BUFS = 64, MAX_CELLS = 40, MAX_KNOBS = 8, CONST = 0xff;
const HEAD = 116, OP_SIZE = 64;
export const PROGRAM_SIZE = HEAD + MAX_OPS * OP_SIZE;

export interface KnobInfo {
  box: string;
  name: string;
  lo: number;
  hi: number;
  def: number;
  unit: number;
  log: boolean;
}
export interface Problem {
  text: string;
  box?: string;
}
export interface Compiled {
  program: Uint8Array;
  knobs: KnobInfo[];
  stereo: boolean;
  /** The ops it runs (cost.json's keys), for the DSP estimate. */
  ops: string[];
  notes: Problem[];
}
export class CompileError extends Error {
  constructor(public problems: Problem[]) {
    super(problems[0]?.text);
  }
}

interface Step {
  key: string;
  box: Box;
  half: "" | "read" | "write";
  needs: string[];
}

/** The boxes in the order they run. A Delay inside a loop runs in two halves, so the loop is exact; where a loop has no
 *  Delay, what goes round it arrives a block (0.7 ms) late. */
function order(e: Effect, used: Box[]): { steps: Step[]; late: Set<string> } {
  const ids = new Set(used.map((b) => b.id));
  const feeds = new Map<string, string[]>(used.map((b) => [b.id, []]));
  for (const w of e.wires) if (ids.has(w.from) && ids.has(w.to)) feeds.get(w.to)!.push(w.from);
  // what reaches what, backwards
  const reach = (from: string) => {
    const seen = new Set<string>(), todo = [...feeds.get(from)!];
    while (todo.length) {
      const id = todo.pop()!;
      if (!seen.has(id)) {
        seen.add(id);
        todo.push(...feeds.get(id)!);
      }
    }
    return seen;
  };
  const split = new Set(used.filter((b) => b.type === "delay" && reach(b.id).has(b.id)).map((b) => b.id));
  const steps = new Map<string, Step>();
  const audio = (b: Box) => e.wires.filter((w) => w.to === b.id && ids.has(w.from) && boxDef(b.type).ins.some((p) => p.id === w.in)).map((w) => w.from);
  const control = (b: Box) => e.wires.filter((w) => w.to === b.id && ids.has(w.from) && !boxDef(b.type).ins.some((p) => p.id === w.in)).map((w) => w.from);
  for (const b of used) {
    if (split.has(b.id)) {
      steps.set(b.id, { key: b.id, box: b, half: "read", needs: control(b) });
      steps.set(`${b.id}/w`, { key: `${b.id}/w`, box: b, half: "write", needs: [b.id, ...audio(b)] });
    } else steps.set(b.id, { key: b.id, box: b, half: "", needs: [...audio(b), ...control(b)] });
  }
  const out: Step[] = [], state = new Map<string, 1 | 2>(), late = new Set<string>();
  const visit = (key: string) => {
    state.set(key, 1);
    for (const n of steps.get(key)!.needs) {
      if (!state.has(n)) visit(n);
      else if (state.get(n) === 1) late.add(key);
    }
    state.set(key, 2);
    out.push(steps.get(key)!);
  };
  for (const key of steps.keys()) if (!state.has(key)) visit(key);
  return { steps: out, late };
}

/** `live`: for listening, every Delay with room for its longest time, so its Time can move while it plays. */
export function compile(e: Effect, live = false): Compiled {
  const errors: Problem[] = [], notes: Problem[] = [];
  const input = e.boxes.find((b) => b.type === "input")!, output = e.boxes.find((b) => b.type === "output")!;
  const wireTo = (id: string, port: string) => e.wires.find((w) => w.to === id && w.in === port);
  if (!wireTo(output.id, "l") && !wireTo(output.id, "r")) throw new CompileError([{ text: "Nothing is wired to the Output.", box: output.id }]);

  // only what can be heard: what reaches the output, backwards
  const heard = new Set<string>([output.id]), todo = [output.id];
  while (todo.length) {
    const id = todo.pop()!;
    for (const w of e.wires) if (w.to === id && !heard.has(w.from)) {
      heard.add(w.from);
      todo.push(w.from);
    }
  }
  const used = e.boxes.filter((b) => heard.has(b.id));
  for (const b of e.boxes) if (!heard.has(b.id) && b.type !== "input") notes.push({ text: `Left out, because nothing you hear depends on it: ${title(b)}.`, box: b.id });
  if (!heard.has(input.id)) notes.push({ text: "The Input isn't wired to the Output: your playing isn't heard.", box: input.id });

  const knobBoxes = used.filter((b) => b.type === "knob").sort((a, b) => a.y - b.y || a.x - b.x);
  if (knobBoxes.length > MAX_KNOBS) errors.push({ text: `The pedal has room for 8 knobs, and this has ${knobBoxes.length}.`, box: knobBoxes[MAX_KNOBS].id });

  // a buffer for every audio output, a cell for every control value
  const bufs = new Map<string, number>([[`${input.id}.l`, 1], [`${input.id}.r`, 2]]), cells = new Map<string, number>(knobBoxes.map((b, i) => [b.id, i]));
  let nbufs = 3;
  for (const b of used) {
    const d = boxDef(b.type);
    if (b === input || b === output || b.type === "knob") continue;
    if (d.control) cells.set(b.id, cells.size);
    else for (const p of d.outs) bufs.set(`${b.id}.${p.id}`, nbufs++);
  }
  const { steps, late } = order(e, used.filter((b) => b !== input && b !== output && b.type !== "knob"));
  if (steps.length > MAX_OPS || nbufs > MAX_BUFS || cells.size > MAX_CELLS) errors.push({ text: `This is too big for one effect: at most ${MAX_OPS} boxes.` });
  if (errors.length) throw new CompileError(errors);
  // (with a Reverb it makes no difference to hear)
  for (const key of used.some((b) => b.type === "reverb") ? [] : late) {
    const b = steps.find((s) => s.key === key)!.box;
    notes.push({ text: `The loop through ${title(b)} has no Delay in it: what goes round arrives 0.7 ms late.`, box: b.id });
  }

  const bufOf = (id: string, port: string) => {
    const w = wireTo(id, port);
    return w ? (bufs.get(`${w.from}.${w.out}`) ?? 0) : 0;
  };
  const inputRight = e.wires.some((w) => w.from === input.id && w.out === "r" && heard.has(w.to));
  const hasL = !!wireTo(output.id, "l"), hasR = !!wireTo(output.id, "r");
  const stereo = inputRight || (hasL && hasR);
  const outL = bufOf(output.id, hasL ? "l" : "r"), outR = bufOf(output.id, hasR ? "r" : "l");

  const program = new Uint8Array(PROGRAM_SIZE), v = new DataView(program.buffer);
  v.setUint32(0, MAGIC, true);
  v.setUint32(4, VERSION, true);
  // (a delay's short line fills silently before the effect fades in)
  const shortest = used.filter((b) => b.type === "delay" && !b.sync).map((b) => longest(e, b)).filter((ms) => ms <= 60);
  const warm = e.tails || !shortest.length ? 0 : Math.ceil(Math.max(...shortest));
  program.set([steps.length, nbufs, cells.size, knobBoxes.length, e.tails ? 1 : 0, stereo ? 1 : 0, outL, outR, inputRight ? 0 : 1, 0], 8);
  v.setUint16(18, warm, true);

  const knobs = knobBoxes.map((b, i): KnobInfo => {
    const t = knobTarget(e, b.id), share = b.values.value;
    let k: KnobInfo = { box: b.id, name: (b.name ?? "Knob").trim() || "Knob", lo: 0, hi: 1, def: share, unit: UNIT.percent, log: false };
    if (t) {
      const [from, to] = rangeOf(t.box, t.setting), log = !!t.setting.log;
      k = { ...k, lo: Math.min(from, to), hi: Math.max(from, to), def: fromShare(share, from, to, log), unit: UNIT[t.setting.unit ?? "none"], log };
    }
    const at = 20 + 12 * i;
    v.setFloat32(at, k.lo, true);
    v.setFloat32(at + 4, k.hi, true);
    v.setUint32(at + 8, k.log ? 1 : 0, true);
    return k;
  });

  const place = new Map(steps.map((s, i) => [s.key, i]));
  const ops: string[] = [];
  steps.forEach((s, i) => {
    const { box: b, half } = s, d = boxDef(b.type), at = HEAD + OP_SIZE * i;
    const op = half === "read" ? OP.delayRead : half === "write" ? OP.delayWrite : d.op!;
    ops.push(b.type === "drive" ? (b.mode < 4 ? "drive" : "driveRough") : b.type === "phaser" ? `phaser${b.mode}` : b.type);
    if (half === "write") ops.pop(); // (its cost is counted with the read)
    program.set([op, b.mode, b.sync, half === "write" ? place.get(b.id)! : 0], at);
    d.ins.forEach((p, j) => (program[at + 4 + j] = bufOf(b.id, p.id)));
    // (Key: its own input unless another signal is wired there)
    if (d.ins[1]?.id === "key" && !wireTo(b.id, "key")) program[at + 5] = program[at + 4];
    if (d.control) program[at + 8] = cells.get(b.id)!;
    else d.outs.forEach((p, j) => (program[at + 8 + j] = bufs.get(`${b.id}.${p.id}`)!));
    if (b.type === "delay") v.setUint32(at + 12, Math.ceil((live ? 2000 : longest(e, b)) * 48) + 64, true);
    if (d.ins.length && !d.ins.some((p) => wireTo(b.id, p.id))) notes.push({ text: `Nothing goes into ${title(b)}.`, box: b.id });
    for (let j = 0; j < 4; j++) {
      const q = at + 16 + 12 * j, st: Setting | undefined = d.settings[j];
      program[q] = CONST;
      if (!st) continue;
      const w = wireTo(b.id, st.id), cell = w && cells.get(w.from);
      let lo = b.values[st.id], hi = lo;
      if (w && cell != null) {
        [lo, hi] = rangeOf(b, st);
        const k = knobs.find((x) => x.box === w.from);
        if (k && knobTarget(e, w.from)) [lo, hi] = [k.lo, k.hi]; // (the knob counts from its lower end)
        program[q] = cell;
        program[q + 1] = st.log ? 1 : 0;
      }
      v.setFloat32(q + 4, lo, true);
      v.setFloat32(q + 8, hi, true);
    }
  });
  if (e.tails) {
    // the pedal adds the dry signal itself: one that also comes through the drawing would be heard twice
    const wet = new Set(["delay", "reverb"]), seen = new Set<string>();
    const dry = (id: string): boolean =>
      e.wires.some((w) => w.to === id && boxDef(e.boxes.find((b) => b.id === id)!.type).ins.some((p) => p.id === w.in) && !seen.has(w.from) && (seen.add(w.from), w.from === input.id || (!wet.has(e.boxes.find((b) => b.id === w.from)!.type) && dry(w.from))));
    if (dry(output.id)) notes.push({ text: "With Tails on, the pedal adds the dry signal itself. The dry signal also reaches the Output here, so it's heard twice.", box: output.id });
  }
  return { program, knobs, stereo, ops, notes };
}

const title = (b: Box) => (b.type === "knob" ? `the knob ${b.name}` : `the ${boxDef(b.type).title}`);
/** The longest time a Delay can be set to, in ms. */
function longest(e: Effect, b: Box): number {
  const s = boxDef("delay").settings[0];
  if (b.sync) return s.hi; // (at slow tempos a long note is cut to this)
  return e.wires.some((w) => w.to === b.id && w.in === "time") ? Math.max(...rangeOf(b, s)) : b.values.time;
}
export { toShare };

const table = Uint32Array.from({ length: 256 }, (_, n) => {
  for (let k = 0; k < 8; k++) n = n & 1 ? 0xedb88320 ^ (n >>> 1) : n >>> 1;
  return n >>> 0;
});
const crc32 = (b: Uint8Array) => {
  let c = 0xffffffff;
  for (const x of b) c = table[(c ^ x) & 255] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
};
const ascii = (s: string, n: number) => new TextEncoder().encode(s.normalize("NFKD").replace(/[^\x20-\x7e]/g, "")).slice(0, n);

/** The module file. `memory`: the floats the program takes (the player's own count); `cost`: instructions a block. */
export function makeModule(player: Uint8Array, e: Effect, c: Compiled, memory: number, cost: number): Uint8Array {
  const HDR = 128, knobs = new Uint8Array(32 * c.knobs.length), kv = new DataView(knobs.buffer);
  c.knobs.forEach((k, i) => {
    knobs.set(ascii(k.name, 15), 32 * i);
    kv.setFloat32(32 * i + 16, k.lo, true);
    kv.setFloat32(32 * i + 20, k.hi, true);
    kv.setFloat32(32 * i + 24, k.def, true);
    knobs.set([k.unit, k.log ? 1 : 0], 32 * i + 28);
  });
  const p = new DataView(player.buffer, player.byteOffset, player.byteLength);
  let at = -1;
  for (let i = HDR; i + PROGRAM_SIZE <= player.length; i += 4) if (p.getUint32(i, true) === MAGIC && p.getUint32(i + 4, true) === VERSION) at = i;
  if (at < 0) throw new Error("the player doesn't match this Manager");
  const f = new Uint8Array(player.length + knobs.length), v = new DataView(f.buffer);
  f.set(player.subarray(0, HDR));
  f.set(knobs, HDR);
  f.set(player.subarray(HDR), HDR + knobs.length);
  f.set(c.program, at + knobs.length);
  v.setUint32(8, f.length, true);
  v.setUint32(12, 0, true);
  v.setUint32(40, (memory * 4 + 63) & ~63, true);
  v.setUint32(44, Math.round(cost), true);
  v.setUint32(48, (e.tails ? 1 : 0) | (c.stereo ? 2 : 0), true);
  f.set([e.kind, c.knobs.length, 0, 0], 52);
  f.fill(0, 56, 120);
  f.set(ascii(e.name, 23), 56);
  f.set(ascii(e.id, 24), 80);
  f.set(ascii(e.author, 15), 104);
  v.setUint16(120, e.version, true);
  v.setUint32(12, crc32(f), true);
  return f;
}
