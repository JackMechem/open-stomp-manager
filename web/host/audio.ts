// Passthrough (Settings > Audio) in the browser: the chosen input played on the chosen output, as passthrough.rs does
// on the desktop, with the page's own audio. The browser asks for the microphone permission: the pedal is one to it.

import type { AudioDevice, Devices, PassState } from "../../app/src/passthrough";

const OFF: PassState = { running: false, input: null, output: null, format: null, latencyMs: null, underruns: 0, error: null };
type Sink = AudioContext & { setSinkId?(id: string): Promise<void> };

let state = OFF;
let tell: (s: PassState) => void = () => {};
export const onPassthrough = (f: (s: PassState) => void) => (tell = f);
const say = (s: PassState) => {
  state = s;
  tell(s);
};

let live: { ctx: Sink; stream: MediaStream; gain: GainNode; timer: number } | null = null;
/** passthrough_dsp.rs gain_of: a cubic taper. */
const gainOf = (v: number) => (Math.min(100, Math.max(0, v)) / 100) ** 3;

async function devices(): Promise<Devices> {
  let list = await navigator.mediaDevices.enumerateDevices();
  if (!list.some((d) => d.label)) {
    // (names, and the devices beyond the default, come only with the permission)
    const s = await navigator.mediaDevices.getUserMedia({ audio: true });
    list = await navigator.mediaDevices.enumerateDevices();
    s.getTracks().forEach((t) => t.stop());
  }
  const of = (kind: string): AudioDevice[] => {
    const all = list.filter((d) => d.kind === kind);
    const group = all.find((d) => d.deviceId === "default")?.groupId;
    return all
      .filter((d) => d.deviceId !== "default" && d.deviceId !== "communications")
      .map((d) => ({ id: d.deviceId, name: d.label || "Unknown device", default: d.groupId === group, pedal: /stomp/i.test(d.label) }))
      .sort((a, b) => Number(b.default) - Number(a.default));
  };
  return { host: "the browser", inputs: of("audioinput"), outputs: of("audiooutput") };
}

async function stop(error: string | null = null) {
  const l = live;
  live = null;
  if (l) {
    clearInterval(l.timer);
    l.stream.getTracks().forEach((t) => t.stop());
    await l.ctx.close().catch(() => {});
  }
  if (l || error) say({ ...OFF, error });
}

async function start(input: string, output: string, volume: number): Promise<PassState> {
  await stop();
  try {
    const stream = await navigator.mediaDevices.getUserMedia({
      audio: { deviceId: { exact: input }, echoCancellation: false, noiseSuppression: false, autoGainControl: false, channelCount: { ideal: 2 } },
    });
    const ctx: Sink = new AudioContext({ latencyHint: "interactive" });
    const gain = new GainNode(ctx, { gain: gainOf(volume) });
    live = { ctx, stream, gain, timer: 0 };
    if (ctx.setSinkId) await ctx.setSinkId(output);
    new MediaStreamAudioSourceNode(ctx, { mediaStream: stream }).connect(gain).connect(ctx.destination);
    await ctx.resume();
    const track = stream.getAudioTracks()[0];
    const list = await devices();
    const out = list.outputs.find((d) => d.id === output)?.name ?? "the default output";
    track.onended = () => void stop(`${track.label} was disconnected.`);
    const s: PassState = { ...OFF, running: true, input: track.label, output: out, format: `${ctx.sampleRate / 1000} kHz` };
    live.timer = window.setInterval(() => {
      const heard = (track.getSettings() as MediaTrackSettings & { latency?: number }).latency ?? 0;
      say({ ...s, latencyMs: (heard + ctx.baseLatency + ctx.outputLatency) * 1000 });
    }, 1000);
    say(s);
    return s;
  } catch (e) {
    const why = (e as Error).name === "NotAllowedError" ? "The browser wasn't allowed to use the audio input." : String((e as Error).message ?? e);
    await stop(why);
    throw why;
  }
}

/* eslint-disable @typescript-eslint/no-explicit-any */
export const audioCommands: Record<string, (a: any) => unknown> = {
  audio_devices: devices,
  passthrough_state: () => state,
  passthrough_start: ({ input, output, volume }) => start(input, output, volume),
  passthrough_stop: () => stop(),
  passthrough_volume: ({ volume }) => {
    if (live) live.gain.gain.setTargetAtTime(gainOf(volume), live.ctx.currentTime, 0.01);
  },
};
