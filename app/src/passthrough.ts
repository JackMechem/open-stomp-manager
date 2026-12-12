// Passthrough (Settings > Audio): the pedal's USB audio, or any other input, played live on an output of this computer
// such as its speakers. The Rust side (src-tauri/src/passthrough.rs) opens the devices and emits `passthrough` with
// its state; the chosen devices and the volume are kept on this computer, like the theme. It never talks to the pedal,
// so it works the same on either firmware.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useSyncExternalStore } from "react";

/** An input or output (passthrough.rs `AudioDevice`). */
export interface AudioDevice {
  id: string;
  name: string;
  /** The system's default device. */
  default: boolean;
  /** Looks like the pedal ("JME STOMPBOX", "Open Stomp custom firmware"). */
  pedal: boolean;
}

export interface Devices {
  /** The audio system: PulseAudio, ALSA, CoreAudio, WASAPI. */
  host: string;
  inputs: AudioDevice[];
  outputs: AudioDevice[];
}

/** passthrough.rs `PassState`. */
export interface PassState {
  running: boolean;
  input: string | null;
  output: string | null;
  /** "48 kHz stereo → 44.1 kHz stereo". */
  format: string | null;
  latencyMs: number | null;
  underruns: number;
  /** Why it stopped or couldn't start. */
  error: string | null;
}

interface State {
  devices: Devices | null;
  listing: boolean;
  listError: string | null;
  /** The chosen devices' ids (kept even while they're unplugged, so they're picked again when they come back). */
  input: string | null;
  output: string | null;
  /** 0–100. */
  volume: number;
  /** Starting: the devices are being opened. */
  starting: boolean;
  pass: PassState;
}

const INPUT_KEY = "open-stomp.passthrough.input";
const OUTPUT_KEY = "open-stomp.passthrough.output";
const VOLUME_KEY = "open-stomp.passthrough.volume";

function stored(key: string) {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

function store(key: string, value: string | null) {
  try {
    if (value == null) localStorage.removeItem(key);
    else localStorage.setItem(key, value);
  } catch {
    // private window or blocked storage: the choice just isn't remembered
  }
}

const savedVolume = Number(stored(VOLUME_KEY));
let state: State = {
  devices: null,
  listing: false,
  listError: null,
  input: stored(INPUT_KEY),
  output: stored(OUTPUT_KEY),
  volume: stored(VOLUME_KEY) != null && savedVolume >= 0 && savedVolume <= 100 ? savedVolume : 80,
  starting: false,
  pass: { running: false, input: null, output: null, format: null, latencyMs: null, underruns: 0, error: null },
};
const listeners = new Set<() => void>();

function set(patch: Partial<State>) {
  state = { ...state, ...patch };
  listeners.forEach((l) => l());
}

export function usePassthrough<T>(select: (s: State) => T): T {
  return useSyncExternalStore(
    (l) => {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    () => select(state),
  );
}

/** The volume as the slider shows it: the gain passthrough.rs gives it (a cubic taper), in dB. */
export function volumeText(v: number): string {
  if (v <= 0) return "Off";
  const db = 60 * Math.log10(v / 100);
  return `${db > -0.5 ? "0" : Math.round(db)} dB`;
}

/** List the devices again; picks the pedal and the default output the first time. */
export async function refreshDevices() {
  set({ listing: true });
  try {
    const devices = await invoke<Devices>("audio_devices");
    const patch: Partial<State> = { devices, listError: null, listing: false };
    if (state.input == null) {
      const pick = devices.inputs.find((d) => d.pedal);
      if (pick) patch.input = pick.id;
    }
    if (state.output == null) {
      // the system's default, unless that is the pedal itself
      const pick = devices.outputs.find((d) => !d.pedal);
      if (pick) patch.output = pick.id;
    }
    set(patch);
  } catch (e) {
    set({ listing: false, listError: String(e) });
  }
}

export async function startPassthrough() {
  const { input, output, volume } = state;
  if (!input || !output || state.starting) return;
  set({ starting: true });
  try {
    const pass = await invoke<PassState>("passthrough_start", { input, output, volume });
    set({ pass });
  } catch (e) {
    // the `passthrough` event brings the same error; this covers a failed call
    set({ pass: { ...state.pass, running: false, error: String(e) } });
    void refreshDevices();
  } finally {
    set({ starting: false });
  }
}

export async function stopPassthrough() {
  try {
    await invoke("passthrough_stop");
  } catch (e) {
    console.error("passthrough_stop", e);
  }
}

/** Choose the input or output; a running passthrough moves to it. */
export function setDevice(which: "input" | "output", id: string) {
  set({ [which]: id });
  store(which === "input" ? INPUT_KEY : OUTPUT_KEY, id);
  if (state.pass.running) void startPassthrough();
}

let volumeTimer: ReturnType<typeof setTimeout> | undefined;

export function setVolume(volume: number) {
  set({ volume });
  invoke("passthrough_volume", { volume }).catch(() => {});
  clearTimeout(volumeTimer);
  volumeTimer = setTimeout(() => store(VOLUME_KEY, String(volume)), 300);
}

/** Follow the Rust side's state. Call once at startup. */
export function startPassthroughEvents() {
  listen<PassState>("passthrough", ({ payload }) => {
    set({ pass: payload });
    // a device went away: the lists change with it
    if (payload.error) void refreshDevices();
  }).catch((e) => console.error("could not follow passthrough", e));
  invoke<PassState>("passthrough_state")
    .then((pass) => set({ pass }))
    .catch(() => {});
}

// Editing this file during development reloads the window: a hot update would leave some components
// holding the old copy of this state and others the new one.
if (import.meta.hot) import.meta.hot.accept(() => location.reload());
