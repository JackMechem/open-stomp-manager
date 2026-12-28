// Effect Builder: hearing the effect without a pedal. A guitar part made here, an audio file, or an audio input goes
// through player.wasm, the same code as on the pedal.
import { useSyncExternalStore } from "react";
import cost from "./assets/cost.json";
import playerFile from "./assets/player.osfx?url";
import wasmFile from "./assets/player.wasm?url";
import workletCode from "./listen.worklet.js?raw";
import { compile, CompileError, makeModule, type Compiled, type Problem } from "./compile";
import type { Effect } from "./effect";

/** About this many instructions are 1 % of the pedal's DSP (fwModules.ts INSTR_PER_PCT's middle). */
const PER_PCT = 2700;
const costs = cost as Record<string, number>;
export const costOf = (c: Compiled) => costs.base + c.ops.reduce((a, o) => a + (costs[o] ?? 0), 0);

const bytes = (url: string) => fetch(url).then((r) => (r.ok ? r.arrayBuffer() : Promise.reject(new Error(`${r.status}`))));
let module: Promise<WebAssembly.Module> | null = null, player: Promise<Uint8Array> | null = null;
const getModule = () => (module ??= bytes(wasmFile).then((b) => WebAssembly.compile(b)));
const getPlayer = () => (player ??= bytes(playerFile).then((b) => new Uint8Array(b)));

interface Wasm {
  memory: WebAssembly.Memory;
  _initialize(): void;
  graph_program(): number;
  graph_memory(arena: number, floats: number): number;
}
/** The memory a program takes, in floats: the player counts it. */
async function memoryOf(program: Uint8Array): Promise<number> {
  const w = new WebAssembly.Instance(await getModule(), {}).exports as unknown as Wasm, floats = 4 << 20;
  w._initialize();
  const at = w.memory.buffer.byteLength;
  w.memory.grow((floats * 4) >> 16);
  new Uint8Array(w.memory.buffer).set(program, w.graph_program());
  return w.graph_memory(at, floats);
}

export interface Check {
  compiled: Compiled | null;
  problems: Problem[];
  notes: Problem[];
  dsp: number;
  memory: number;
}
/** The pedal's effects share 4 MB: one that takes over half of it is refused here. */
const MOST = 2 << 20;
export async function check(e: Effect): Promise<Check> {
  try {
    const compiled = compile(e), memory = (await memoryOf(compiled.program)) * 4, problems: Problem[] = [];
    if (!memory || memory > MOST) problems.push({ text: "The delays in this take more memory than one effect can have. Use shorter times or fewer Delay boxes." });
    if (!e.name.trim()) problems.push({ text: "The effect needs a name." });
    return { compiled, problems, notes: compiled.notes, dsp: costOf(compiled) / PER_PCT, memory };
  } catch (err) {
    if (err instanceof CompileError) return { compiled: null, problems: err.problems, notes: [], dsp: 0, memory: 0 };
    throw err;
  }
}
export async function build(e: Effect): Promise<Uint8Array> {
  const c = await check(e);
  if (!c.compiled || c.problems.length) throw new Error(c.problems[0].text);
  return makeModule(await getPlayer(), e, c.compiled, c.memory / 4, costOf(c.compiled));
}

export type Source = "guitar" | "file" | "input";
interface State {
  playing: boolean;
  source: Source;
  file: string | null;
  on: boolean;
  volume: number;
  peak: number;
  error: string | null;
}
let state: State = { playing: false, source: "guitar", file: null, on: true, volume: 0.6, peak: 0, error: null };
const listeners = new Set<() => void>();
const set = (p: Partial<State>) => {
  state = { ...state, ...p };
  listeners.forEach((l) => l());
};
export const useListen = <T,>(f: (s: State) => T): T =>
  useSyncExternalStore(
    (l) => {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    () => f(state),
  );

let ctx: AudioContext | null = null, node: AudioWorkletNode | null = null, gain: GainNode | null = null;
let from: AudioNode | null = null, stream: MediaStream | null = null, fileAudio: AudioBuffer | null = null, guitar: AudioBuffer | null = null;
let shape = "", current: Effect | null = null;

/** The same boxes and wires: only settings differ, so they can change while it plays. */
function shapeOf(p: Uint8Array) {
  const c = p.slice();
  c.fill(0, 20, 116);
  for (let at = 116 + 16; at < c.length; at += 64) for (let i = 0; i < 4; i++) c.fill(0, at + 12 * i + 4, at + 12 * i + 12);
  return c.join();
}
/** Play `e` from now on (called as it is drawn). */
export function hear(e: Effect) {
  current = e;
  if (!node) return;
  let c: Compiled;
  try {
    c = compile(e, true);
  } catch {
    return; // (unfinished: what was playing plays on)
  }
  const s = shapeOf(c.program), live = s === shape;
  shape = s;
  node.port.postMessage({ program: c.program, live, stereo: c.stereo, knobs: c.knobs.map((k) => k.def) });
}

async function setUp() {
  if (ctx) return ctx;
  const c = new AudioContext({ sampleRate: 48000, latencyHint: "interactive" });
  const url = URL.createObjectURL(new Blob([workletCode], { type: "text/javascript" }));
  try {
    await c.audioWorklet.addModule(url);
    const n = new AudioWorkletNode(c, "effect-builder", { outputChannelCount: [2], processorOptions: { module: await getModule() } });
    n.port.onmessage = ({ data }) => {
      if (data.failed) set({ error: "This effect takes too much memory to play here." });
      else if (state.playing) set({ peak: data.peak });
    };
    gain = new GainNode(c, { gain: state.volume ** 2 });
    n.connect(gain).connect(c.destination);
    node = n;
    ctx = c;
    shape = "";
  } catch (e) {
    await c.close();
    throw e;
  } finally {
    URL.revokeObjectURL(url);
  }
  return ctx!;
}
function unplug() {
  if (from instanceof AudioBufferSourceNode) from.stop();
  from?.disconnect();
  from = null;
  stream?.getTracks().forEach((t) => t.stop());
  stream = null;
}
let starting = 0;
export async function play(source: Source = state.source) {
  const mine = ++starting;
  set({ error: null, source });
  try {
    const c = await setUp();
    await c.resume();
    let next: AudioNode;
    let got: MediaStream | null = null;
    if (source === "input") {
      got = await navigator.mediaDevices.getUserMedia({ audio: { echoCancellation: false, noiseSuppression: false, autoGainControl: false, channelCount: { ideal: 2 } } });
      next = new MediaStreamAudioSourceNode(c, { mediaStream: got });
    } else {
      const buffer = source === "file" && fileAudio ? fileAudio : (guitar ??= guitarPart(c));
      const b = new AudioBufferSourceNode(c, { buffer, loop: true });
      b.start();
      next = b;
    }
    if (mine !== starting) {
      got?.getTracks().forEach((t) => t.stop());
      return; // (stopped, or another source chosen, meanwhile)
    }
    unplug();
    from = next;
    stream = got;
    next.connect(node!);
    node!.port.postMessage({ on: state.on });
    if (current) hear(current);
    set({ playing: true });
  } catch (e) {
    if (mine !== starting) return;
    stop();
    set({ error: (e as Error).name === "NotAllowedError" ? "The browser wasn't allowed to use the audio input." : `Couldn't play: ${(e as Error).message}` });
  }
}
export function stop() {
  starting++;
  unplug();
  void ctx?.suspend();
  set({ playing: false, peak: 0 });
}
export async function useFile(f: File) {
  try {
    const c = await setUp();
    fileAudio = await c.decodeAudioData(await f.arrayBuffer());
    set({ file: f.name });
    await play("file");
  } catch {
    set({ error: `${f.name} isn't an audio file that can be played here.` });
  }
}
export function setOn(on: boolean) {
  set({ on });
  node?.port.postMessage({ on });
}
export function setVolume(volume: number) {
  set({ volume });
  if (gain && ctx) gain.gain.setTargetAtTime(volume ** 2, ctx.currentTime, 0.01);
}

/** A clean guitar part, worked out here: plucked strings (Karplus-Strong), chords picked and strummed, then a riff. */
function guitarPart(c: AudioContext): AudioBuffer {
  const fs = c.sampleRate, beat = 60 / 100, len = Math.round(fs * beat * 16), out = new Float32Array(len);
  let seed = 7;
  const noise = () => ((seed = (seed * 16807) % 2147483647) / 2147483647) * 2 - 1;
  const pluck = (at: number, midi: number, level: number, hold: number) => {
    const start = Math.round(at * beat * fs), period = fs / (440 * 2 ** ((midi - 69) / 12)), n = Math.floor(period - 0.5), frac = period - 0.5 - n;
    const line = new Float32Array(n + 1);
    let low = 0;
    for (let i = 0; i < n; i++) line[i] = low += 0.45 * (noise() - low);
    const pick = Math.max(1, Math.round(n * 0.17)), burst = line.slice();
    for (let i = 0; i < n; i++) line[i] = burst[i] - 0.8 * burst[(i + n - pick) % n];
    const loss = 0.5 ** (1 / (fs * (hold / 3) / n)), dur = Math.round(hold * beat * fs * 1.15), end = Math.round(hold * beat * fs);
    let i = 0, last = 0, ap = 0, apx = 0;
    for (let t = 0; t < dur; t++) {
      const x = line[i], avg = 0.5 * (x + last);
      last = x;
      const v = frac * (avg - ap) + apx; // (an all-pass for the fraction of a sample, so it is in tune)
      apx = avg;
      ap = v;
      line[i] = v * loss * (t > end ? 0.997 : 1);
      i = (i + 1) % n;
      out[(start + t) % len] += x * level * Math.min(1, t / 24);
    }
  };
  const chords = [[40, 47, 52, 55, 59, 64], [48, 52, 55, 60, 64], [43, 47, 50, 55, 59, 67], [50, 57, 62, 66]];
  chords.forEach((ch, bar) => {
    if (bar < 2) [0, 2, 3, 4, 3, 2, 4, 3].forEach((s, i) => pluck(bar * 4 + i / 2, ch[Math.min(i ? s : 0, ch.length - 1)], i % 4 ? 0.5 : 0.65, 2));
    else for (const [b, l] of [[0, 1], [1.5, 0.6], [2, 0.8]]) ch.forEach((m, i) => pluck(bar * 4 + b + i * 0.02, m, 0.34 * l, bar === 3 && b === 2 ? 1.2 : 1.6));
  });
  [[15, 52], [15.25, 55], [15.5, 57], [15.75, 55]].forEach(([b, m]) => pluck(b, m, 0.6, 0.4));
  let peak = 0;
  for (const v of out) peak = Math.max(peak, Math.abs(v));
  const buffer = c.createBuffer(1, len, fs);
  buffer.copyToChannel(out.map((v) => (v * 0.45) / peak), 0);
  return buffer;
}
