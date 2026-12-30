// The last minute of the pedal's DSP load, from its status lines, for the DSP popup's graph.

export interface DspSample {
  at: number;
  /** The load now, and the highest since the line before, in %. */
  dsp: number;
  peak: number;
}

export const DSP_SPAN_MS = 60_000;
let samples: DspSample[] = [];
let lastT = -1;

/** Add a status line's figures. `t`: the pedal's uptime; going back means it restarted (or is another pedal), so the graph starts again. */
export function addDspSample(t: number, dsp: number, peak: number) {
  if (t === lastT) return;
  if (t < lastT) samples = [];
  lastT = t;
  const at = Date.now();
  samples = [...samples.filter((s) => at - s.at <= DSP_SPAN_MS), { at, dsp, peak: Math.max(peak, dsp) }];
}

export const dspHistory = () => samples;
