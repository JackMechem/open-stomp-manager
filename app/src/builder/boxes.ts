// Effect Builder: the boxes an effect is drawn with. Each is one op of the player (open-stomp-firmware:
// firmware/sdk/graph/program.h and player.h, which say what each op does with its modes and settings).

/** Pedal units (osfx_abi.h): what a knob made from a setting shows. */
export const UNIT = { none: 0, percent: 1, db: 2, hz: 3, ms: 4, semitones: 6, ratio: 7 } as const;
/** The player's ops (program.h Type). */
export const OP = {
  lfo: 1, envelope: 2, math: 3, gain: 4, level: 5, mix: 6, add: 7, multiply: 8, pan: 9, oscillator: 10, drive: 11, crush: 12,
  filter: 13, eq: 14, phaser: 15, pitch: 16, compressor: 17, gate: 18, reverb: 19, delay: 20, delayRead: 21, delayWrite: 22,
} as const;

export interface Setting {
  id: string;
  name: string;
  lo: number;
  hi: number;
  def: number;
  unit?: keyof typeof UNIT;
  /** Moves in ratios (Hz, ms). */
  log?: boolean;
  /** Shown after the value where the pedal has no unit for it. */
  suffix?: string;
}
export interface Port {
  id: string;
  name: string;
}
export type Group = "Signal" | "Control" | "Tone" | "Drive" | "Dynamics" | "Movement" | "Time";
export interface BoxDef {
  type: string;
  title: string;
  group: Group;
  help: string;
  op?: number;
  ins: Port[];
  outs: Port[];
  /** Makes a control value (0 to 100 %) for other boxes' settings. */
  control?: boolean;
  settings: Setting[];
  modes?: string[];
  modeName?: string;
  /** The setting the tempo can set instead (its note value). */
  sync?: string;
}

const IN: Port[] = [{ id: "in", name: "In" }];
const OUT: Port[] = [{ id: "out", name: "Out" }];
const VALUE: Port[] = [{ id: "value", name: "Value" }];
const LR: Port[] = [{ id: "l", name: "Left" }, { id: "r", name: "Right" }];
const freq = (def: number, name = "Frequency"): Setting => ({ id: "freq", name, lo: 20, hi: 18000, def, unit: "hz", log: true });

export const BOXES: BoxDef[] = [
  { type: "input", title: "Input", group: "Signal", help: "What goes into the effect. Wire only Left and it carries both sides mixed.", ins: [], outs: LR, settings: [] },
  { type: "output", title: "Output", group: "Signal", help: "What comes out. Wire only Left for a mono effect.", ins: LR, outs: [], settings: [] },
  { type: "gain", title: "Gain", group: "Signal", help: "Louder or quieter, in dB.", op: OP.gain, ins: IN, outs: OUT, settings: [{ id: "gain", name: "Gain", lo: -60, hi: 40, def: 0, unit: "db" }] },
  { type: "level", title: "Level", group: "Signal", help: "From silent to full, in percent. An LFO on it makes a tremolo.", op: OP.level, ins: IN, outs: OUT, settings: [{ id: "level", name: "Level", lo: 0, hi: 1, def: 1, unit: "percent" }] },
  { type: "mix", title: "Mix", group: "Signal", help: "Fades from A to B. Usually A is the dry signal and B the effect.", op: OP.mix, ins: [{ id: "a", name: "A" }, { id: "b", name: "B" }], outs: OUT, settings: [{ id: "mix", name: "Mix", lo: 0, hi: 1, def: 0.5, unit: "percent" }] },
  { type: "add", title: "Add", group: "Signal", help: "Up to four signals together.", op: OP.add, ins: ["A", "B", "C", "D"].map((n) => ({ id: n.toLowerCase(), name: n })), outs: OUT, settings: [] },
  { type: "pan", title: "Pan", group: "Signal", help: "Places a signal between left and right.", op: OP.pan, ins: IN, outs: LR, settings: [{ id: "pan", name: "Position", lo: 0, hi: 1, def: 0.5, unit: "percent" }] },

  { type: "knob", title: "Knob", group: "Control", help: "A knob on the pedal. Wire it to a setting.", ins: [], outs: VALUE, control: true, settings: [{ id: "value", name: "Default", lo: 0, hi: 1, def: 0.5, unit: "percent" }] },
  { type: "lfo", title: "LFO", group: "Control", help: "A value that swings up and down by itself.", op: OP.lfo, ins: [], outs: VALUE, control: true, settings: [{ id: "rate", name: "Rate", lo: 0.05, hi: 15, def: 1, unit: "hz", log: true }], modes: ["Sine", "Triangle", "Square", "Saw"], modeName: "Shape", sync: "rate" },
  { type: "envelope", title: "Envelope", group: "Control", help: "A value that follows how hard you play.", op: OP.envelope, ins: IN, outs: VALUE, control: true, settings: [{ id: "sens", name: "Sensitivity", lo: 0, hi: 40, def: 12, unit: "db" }, { id: "attack", name: "Attack", lo: 0.5, hi: 200, def: 5, unit: "ms", log: true }, { id: "release", name: "Release", lo: 10, hi: 2000, def: 150, unit: "ms", log: true }] },
  { type: "math", title: "Combine", group: "Control", help: "Makes one value of two. Multiply an LFO by a knob and the knob sets its depth.", op: OP.math, ins: [], outs: VALUE, control: true, settings: [{ id: "a", name: "A", lo: 0, hi: 1, def: 1, unit: "percent" }, { id: "b", name: "B", lo: 0, hi: 1, def: 1, unit: "percent" }, { id: "blend", name: "Blend", lo: 0, hi: 1, def: 0.5, unit: "percent" }], modes: ["Multiply", "Add", "Blend A to B"], modeName: "How" },

  { type: "filter", title: "Filter", group: "Tone", help: "Lets through what is below, above or around a frequency.", op: OP.filter, ins: IN, outs: OUT, settings: [freq(1000), { id: "res", name: "Resonance", lo: 0, hi: 1, def: 0.2, unit: "percent" }], modes: ["Low-Pass", "High-Pass", "Band-Pass", "Notch"], modeName: "Type" },
  { type: "eq", title: "EQ Band", group: "Tone", help: "Boosts or cuts around, below or above a frequency.", op: OP.eq, ins: IN, outs: OUT, settings: [freq(800), { id: "gain", name: "Gain", lo: -18, hi: 18, def: 0, unit: "db" }, { id: "q", name: "Q", lo: 0.3, hi: 8, def: 0.8, log: true }], modes: ["Bell", "Low Shelf", "High Shelf"], modeName: "Type" },

  { type: "drive", title: "Drive", group: "Drive", help: "Clips the signal. The Smooth ones cost the most processing; Rough costs far less but sounds harsher up high.", op: OP.drive, ins: IN, outs: OUT, settings: [{ id: "drive", name: "Drive", lo: 0, hi: 60, def: 20, unit: "db" }, { id: "level", name: "Level", lo: -40, hi: 12, def: -10, unit: "db" }], modes: ["Soft (Smooth)", "Hard (Smooth)", "Tube (Smooth)", "Fuzz (Smooth)", "Soft (Rough)", "Hard (Rough)", "Tube (Rough)", "Fuzz (Rough)"], modeName: "Type" },
  { type: "crush", title: "Bit Crusher", group: "Drive", help: "Fewer bits and a lower sample rate: a broken digital sound.", op: OP.crush, ins: IN, outs: OUT, settings: [{ id: "bits", name: "Bits", lo: 1, hi: 16, def: 8 }, { id: "rate", name: "Sample Rate", lo: 500, hi: 48000, def: 12000, unit: "hz", log: true }] },

  { type: "compressor", title: "Compressor", group: "Dynamics", help: "Evens out loud and quiet. Key: another signal that decides when (else its own input).", op: OP.compressor, ins: [...IN, { id: "key", name: "Key" }], outs: OUT, settings: [{ id: "threshold", name: "Threshold", lo: -60, hi: 0, def: -24, unit: "db" }, { id: "ratio", name: "Ratio", lo: 1, hi: 20, def: 4, unit: "ratio", log: true }, { id: "attack", name: "Attack", lo: 0.2, hi: 100, def: 8, unit: "ms", log: true }, { id: "release", name: "Release", lo: 10, hi: 1000, def: 120, unit: "ms", log: true }] },
  { type: "gate", title: "Gate", group: "Dynamics", help: "Silent below a threshold.", op: OP.gate, ins: [...IN, { id: "key", name: "Key" }], outs: OUT, settings: [{ id: "threshold", name: "Threshold", lo: -90, hi: -10, def: -60, unit: "db" }, { id: "release", name: "Release", lo: 5, hi: 1000, def: 80, unit: "ms", log: true }] },

  { type: "phaser", title: "Phaser", group: "Movement", help: "Mix it with the dry signal and move its Frequency with an LFO.", op: OP.phaser, ins: IN, outs: OUT, settings: [freq(800), { id: "feedback", name: "Feedback", lo: 0, hi: 0.9, def: 0.3, unit: "percent" }], modes: ["2 Stages", "4 Stages", "6 Stages", "8 Stages"], modeName: "Stages" },
  { type: "pitch", title: "Pitch", group: "Movement", help: "Shifts the pitch. Best for detuning and small steps; bigger ones waver.", op: OP.pitch, ins: IN, outs: OUT, settings: [{ id: "shift", name: "Shift", lo: -12, hi: 12, def: 0.1, unit: "semitones" }] },
  { type: "oscillator", title: "Oscillator", group: "Movement", help: "A steady tone. Multiply it with your signal for a ring modulator.", op: OP.oscillator, ins: [], outs: OUT, settings: [{ id: "freq", name: "Frequency", lo: 20, hi: 4000, def: 220, unit: "hz", log: true }], modes: ["Sine", "Triangle", "Square", "Saw"], modeName: "Shape" },
  { type: "multiply", title: "Multiply", group: "Movement", help: "One signal times another: a ring modulator.", op: OP.multiply, ins: [{ id: "a", name: "A" }, { id: "b", name: "B" }], outs: OUT, settings: [] },

  { type: "delay", title: "Delay", group: "Time", help: "Gives only the repeats. Short times moved by an LFO make a chorus. You can also wire its output back into itself through other boxes.", op: OP.delay, ins: IN, outs: OUT, settings: [{ id: "time", name: "Time", lo: 0.1, hi: 2000, def: 400, unit: "ms", log: true }, { id: "feedback", name: "Feedback", lo: 0, hi: 1, def: 0, unit: "percent" }, { id: "tone", name: "Repeats Tone", lo: 300, hi: 18000, def: 18000, unit: "hz", log: true }], sync: "time" },
  { type: "reverb", title: "Reverb", group: "Time", help: "Gives only the reverb, left and right.", op: OP.reverb, ins: IN, outs: LR, settings: [{ id: "decay", name: "Decay", lo: 0.3, hi: 12, def: 2.5, suffix: "s", log: true }, { id: "tone", name: "Tone", lo: 500, hi: 16000, def: 5000, unit: "hz", log: true }, { id: "predelay", name: "Pre-Delay", lo: 1, hi: 49, def: 15, unit: "ms" }] },
];
export const GROUPS: Group[] = ["Signal", "Control", "Tone", "Drive", "Dynamics", "Movement", "Time"];
const byType = new Map(BOXES.map((b) => [b.type, b]));
export const boxDef = (type: string): BoxDef => {
  const d = byType.get(type);
  if (!d) throw new Error(`no such box: ${type}`);
  return d;
};
export const hasBox = (type: string) => byType.has(type);

/** The pedal's note values (os::Note), after Off. */
export const NOTES = ["Off", "1/1", "1/2", "1/4 Dotted", "1/4", "1/4 Triplet", "1/8 Dotted", "1/8", "1/8 Triplet", "1/16"];

export function valueText(s: Setting, v: number): string {
  const digits = (x: number) => (Math.abs(x) >= 100 ? x.toFixed(0) : Math.abs(x) >= 10 ? x.toFixed(1) : x.toFixed(2)).replace(/(\.\d*?)0+$/, "$1").replace(/\.$/, "");
  switch (s.unit) {
    case "percent": return `${Math.round(v * 100)}%`;
    case "hz": return v >= 1000 ? `${digits(v / 1000)} kHz` : `${digits(v)} Hz`;
    case "db": return `${v > 0 ? "+" : ""}${digits(v)} dB`;
    case "ms": return v >= 1000 ? `${digits(v / 1000)} s` : `${digits(v)} ms`;
    case "semitones": return `${v > 0 ? "+" : ""}${digits(v)} st`;
    case "ratio": return `${digits(v)}:1`;
    default: return digits(v) + (s.suffix ? ` ${s.suffix}` : "");
  }
}
/** A setting's value as 0..1 of a range (and back), in ratios where it moves so. */
export const toShare = (v: number, lo: number, hi: number, log?: boolean) => (log ? Math.log(v / lo) / Math.log(hi / lo) : (v - lo) / (hi - lo));
export const fromShare = (t: number, lo: number, hi: number, log?: boolean) => (log ? lo * (hi / lo) ** t : lo + (hi - lo) * t);
