// Effect Builder: effects to start from. Each is a small drawing; the layout is worked out from the columns.
import { makeBox, newId, type Box, type Effect, type Kind, type Wire } from "./effect";

type Spec = [id: string, type: string, x: number, y: number, set?: Partial<Pick<Box, "values" | "ranges" | "mode" | "sync" | "name">>];
const make = (name: string, about: string, kind: Kind, tails: boolean, boxes: Spec[], wires: string[]) => ({
  name,
  about,
  effect: (): Effect => ({
    format: "open-stomp-effect", v: 1, id: newId(), name, author: "", version: 1, kind, tails,
    boxes: boxes.map(([id, type, x, y, set]) => {
      const b = makeBox(type, id, Math.round(x * 0.125) * 10, y);
      return { ...b, ...set, values: { ...b.values, ...set?.values } };
    }),
    wires: wires.map((w): Wire => {
      const [a, b] = w.split(" > "), [from, out] = a.split("."), [to, input] = b.split(".");
      return { from, out, to, in: input };
    }),
  }),
});
const knob = (name: string, value: number) => ({ name, values: { value } });

export const EXAMPLES = [
  make("Tremolo", "An LFO moving the level, with a knob for its depth.", 1, false,
    [["in", "input", 40, 60], ["speed", "knob", 40, 240, knob("Speed", 0.7)], ["depth", "knob", 40, 400, knob("Depth", 0.7)],
      ["lfo", "lfo", 300, 240], ["amount", "math", 560, 240], ["vol", "level", 820, 60, { ranges: { level: [1, 0] } }], ["out", "output", 1080, 60]],
    ["in.l > vol.in", "vol.out > out.l", "speed.value > lfo.rate", "lfo.value > amount.a", "depth.value > amount.b", "amount.value > vol.level"]),
  make("Chorus", "A short delay swept by an LFO, mixed with the dry signal.", 1, false,
    [["in", "input", 40, 60], ["rate", "knob", 40, 240, knob("Rate", 0.5)], ["mix", "knob", 40, 400, knob("Mix", 0.7)],
      ["lfo", "lfo", 300, 240, { ranges: { rate: [0.1, 5] } }], ["d", "delay", 560, 160, { ranges: { time: [5, 11] } }], ["m", "mix", 820, 60, { ranges: { mix: [0, 0.7] } }], ["out", "output", 1080, 60]],
    ["in.l > d.in", "in.l > m.a", "d.out > m.b", "m.out > out.l", "rate.value > lfo.rate", "lfo.value > d.time", "mix.value > m.mix"]),
  make("Filtered Delay", "Repeats that go through a filter and a soft drive each time round.", 2, true,
    [["in", "input", 40, 60], ["time", "knob", 40, 220, knob("Time", 0.65)], ["fb", "knob", 40, 380, knob("Feedback", 0.5)], ["tone", "knob", 40, 540, knob("Tone", 0.5)], ["mix", "knob", 820, 400, knob("Mix", 0.4)],
      ["sum", "add", 300, 60], ["d", "delay", 560, 60, { ranges: { time: [50, 1200] } }], ["f", "filter", 560, 340, { ranges: { freq: [400, 6000] }, values: { res: 0.3 } }], ["back", "level", 300, 340], ["wet", "level", 1080, 60], ["out", "output", 1340, 60]],
    ["in.l > sum.a", "sum.out > d.in", "d.out > f.in", "f.out > back.in", "back.out > sum.b", "f.out > wet.in", "wet.out > out.l", "time.value > d.time", "fb.value > back.level", "tone.value > f.freq", "mix.value > wet.level"]),
  make("Auto Wah", "A filter that opens when you play harder.", 1, false,
    [["in", "input", 40, 60], ["sens", "knob", 40, 260, knob("Sensitivity", 0.5)], ["res", "knob", 300, 440, knob("Peak", 0.75)],
      ["env", "envelope", 300, 200], ["f", "filter", 560, 60, { mode: 2, ranges: { freq: [250, 2600] } }], ["boost", "gain", 820, 60, { values: { gain: 6 } }], ["out", "output", 1080, 60]],
    ["in.l > f.in", "in.l > env.in", "env.value > f.freq", "sens.value > env.sens", "res.value > f.res", "f.out > boost.in", "boost.out > out.l"]),
  make("Overdrive", "Lows trimmed before the clipping, highs after it.", 0, false,
    [["in", "input", 40, 60], ["gain", "knob", 300, 300, knob("Drive", 0.45)], ["level", "knob", 300, 460, knob("Level", 0.6)], ["tone", "knob", 560, 380, knob("Tone", 0.5)],
      ["tight", "filter", 300, 60, { mode: 1, values: { freq: 350, res: 0.2 } }], ["d", "drive", 560, 60, { ranges: { drive: [6, 50], level: [-30, 0] } }], ["t", "filter", 820, 60, { ranges: { freq: [900, 7000] } }], ["out", "output", 1080, 60]],
    ["in.l > tight.in", "tight.out > d.in", "d.out > t.in", "t.out > out.l", "gain.value > d.drive", "level.value > d.level", "tone.value > t.freq"]),
  make("Shimmer Reverb", "The reverb, and an octave up fed back into it.", 3, true,
    [["in", "input", 40, 60], ["decay", "knob", 300, 560, knob("Decay", 0.6)], ["shim", "knob", 40, 420, knob("Shimmer", 0.4)], ["mix", "knob", 820, 420, knob("Mix", 0.4)],
      ["sum", "add", 300, 60], ["r", "reverb", 560, 60], ["up", "pitch", 560, 400, { values: { shift: 12 } }], ["back", "level", 300, 400, { ranges: { level: [0, 0.6] } }], ["l", "level", 1080, 60], ["rr", "level", 1080, 240], ["out", "output", 1340, 60]],
    ["in.l > sum.a", "sum.out > r.in", "r.l > up.in", "up.out > back.in", "back.out > sum.b", "r.l > l.in", "r.r > rr.in", "l.out > out.l", "rr.out > out.r", "decay.value > r.decay", "shim.value > back.level", "mix.value > l.level", "mix.value > rr.level"]),
];
