// The JSON the Rust side sends (src-tauri/src/view.rs and hub.rs). Keep the two in step.

export type ConnStatus =
  | { kind: "disconnected" }
  | { kind: "connected"; port: string; output: boolean; bluetooth: boolean }
  | { kind: "replaying"; file: string; progress: number };

export interface Conn {
  status: ConnStatus;
  ports: string[];
  sync: { done: number; total: number };
  listenOnly: boolean;
  /** Connected and not listen-only: the app may send to the pedal. */
  editable: boolean;
  /** Also knows the live preset, so effect edits are allowed. */
  canEditSound: boolean;
  firmware: string | null;
  product: string | null;
  replayPath: string | null;
}

export interface PresetItem {
  index: number;
  label: string;
  /** null until the startup sync has read it. */
  name: string | null;
  /** The user AMP / IR slot (0–9) it uses, if any. */
  userAmp: number | null;
  userIr: number | null;
}

export interface Presets {
  current: number | null;
  modified: boolean;
  items: PresetItem[];
}

export type ParamKind = "knob" | "bipolar" | "enum";

export interface Param {
  slot: number;
  name: string;
  kind: ParamKind;
  options: string[];
  value: number;
  display: string;
}

export type ModuleKey = "odfx" | "amp" | "cab" | "mod" | "delay" | "reverb" | "gate" | "eq" | "loop" | "drum" | "wah" | "split";

export interface Block {
  module: number;
  key: ModuleKey;
  title: string;
  effect: boolean;
  on: boolean;
  model: number;
  summary: string;
  params: Param[];
}

export interface Live {
  known: boolean;
  name: string;
  volume: number;
  /** Module numbers in signal order: the eight effect blocks (GATE included), then looper and drum. */
  chain: number[];
  /** Indexed by module number. */
  blocks: Block[];
  followed: number;
  /** The module page the pedal's display shows. */
  page: number | null;
}

export interface Extras {
  tuner: { active: boolean; detected: boolean; note: string | null; cents: number | null };
  looper: {
    /** 0 empty, 1 recording, 2 playing, 3 overdubbing, 4 stopped. */
    state: number;
    stateName: string;
    /** 0 none, 1 an overdub (undo available), 2 the base layer only. */
    layers: number;
    recLevel: number | null;
    playLevel: number | null;
    sync: boolean | null;
    /** 0 NR, else AR. */
    mode: number | null;
  };
  drum: { playing: boolean; pattern: number | null; patternName: string | null; level: number | null; bpm: number | null };
}

export interface Settings {
  /** 0–20 = −10…+10 dB. */
  inputTrim: number;
  eqBass: number;
  eqMid: number;
  eqTreble: number;
  wireless: boolean;
  loopback: boolean;
}

export interface Slot {
  /** null until the sync has read it. */
  name: string | null;
  /** The name when the slot holds an import; null when it's empty. */
  inUse: string | null;
}

export interface DeviceInfo {
  product: string | null;
  firmware: string | null;
  modelId: string | null;
  settings: Settings | null;
  userAmps: Slot[];
  userIrs: Slot[];
}

export interface LogSummary {
  generation: number;
  count: number;
  total: number;
}

export type SlotKind = "amp" | "ir";

export interface ImportState {
  job: {
    kind: SlotKind;
    slot: number;
    name: string;
    optimised: boolean;
    done: number;
    total: number;
    startedMs: number;
  } | null;
  outcome: { text: string; error: boolean } | null;
}

export interface RestoreState {
  job: {
    /** "converting" can be cancelled; "writing" runs to the end. */
    stage: "converting" | "writing";
    text: string;
    done: number;
    total: number;
    startedMs: number;
  } | null;
  outcome: { text: string; error: boolean } | null;
}

/** What importing a preset file would do (backup.rs `Plan`, from `read_preset_file`). */
export interface Plan {
  path: string;
  createdBy: string;
  created: string;
  presets: { index: number; name: string; models: number[] }[];
  models: PlanModel[];
  hasSettings: boolean;
}

export interface PlanModel {
  kind: SlotKind;
  /** The slot it was in when exported. */
  slot: number;
  name: string;
  /** The file has the model itself, not just its name. */
  hasData: boolean;
  /** ...already converted, so it uploads without converting again. */
  converted: boolean;
  /** The pedal slot that already holds it (same name). */
  found: number | null;
  /** Where it goes by default; null leaves it out. */
  target: number | null;
}

/** `export_presets` result. */
export interface ExportResult {
  presets: number;
  models: number;
  /** Models exported by name only. */
  missing: string[];
}

export interface Catalog {
  /** [style, [[pattern value, name], …]] */
  drumStyles: [string, [number, string][]][];
  devFlags: string[];
  appVersion: string;
  libVersion: string;
}

export interface Sections {
  conn?: Conn;
  presets?: Presets;
  live?: Live;
  /** Model names per module number. */
  models?: string[][];
  extras?: Extras;
  device?: DeviceInfo;
  log?: LogSummary;
  import?: ImportState;
  restore?: RestoreState;
  /** Replies received / expected while an export reads models from the pedal. */
  export?: { done: number; total: number } | null;
  update?: UpdateState;
  catalog?: Catalog;
}

/** The update check (update.rs). `manual`: the user asked, so even "nothing new" is shown. */
export type UpdateState =
  | { kind: "idle" }
  | { kind: "checking"; manual: boolean }
  | { kind: "upToDate"; manual: boolean }
  /** Newer, but this copy (Linux, portable, Nix) is updated by hand. */
  | { kind: "available"; version: string; url: string }
  | { kind: "downloading"; version: string; percent: number | null }
  /** Downloaded; installs once the import / restore / export in progress is done. */
  | { kind: "ready"; version: string }
  | { kind: "installing"; version: string }
  | { kind: "failed"; message: string; url: string };

export interface LogRow {
  id: number;
  kind: "event" | "mark" | "info" | "error";
  time: string;
  origin: "pedal" | "host";
  /** A module key for effects, else the category ("preset", "tuner", …). */
  category: string;
  categoryTitle: string;
  subject: string;
  value: string;
  from: string | null;
  count: number;
  plumbing: boolean;
  raw: string;
  /** Of a pedal on Open Stomp: `category` is a LogTopic. */
  openStomp: boolean;
}

/** What a row of a pedal on Open Stomp is about (fw_log.rs Topic). */
export type LogTopic = "problems" | "presets" | "effects" | "looper" | "tuner" | "system" | "power" | "usb" | "bluetooth" | "readings" | "commands";

export interface LogFilter {
  presets: boolean;
  effects: boolean;
  looper: boolean;
  drum: boolean;
  tuner: boolean;
  device: boolean;
  sysex: boolean;
  verbose: boolean;
  pedal: boolean;
  host: boolean;
  topics: LogTopic[];
  search: string;
}

export type Activity =
  | { kind: "module"; module: number; slot: number | null; host: boolean }
  | { kind: "preset"; host: boolean };

export interface Patch {
  seq: number;
  sections: Sections;
  activity: Activity[];
  /** Messages received from / sent to the pedal since the last patch. */
  rx: number;
  tx: number;
}

export interface Snapshot {
  seq: number;
  sections: Sections;
}

/** What the frontend can ask the Rust side for (hub::Cmd). */
export type Cmd =
  | { type: "selectPreset"; index: number }
  | { type: "setHead"; module: number; model: number; on: boolean }
  | { type: "setParam"; module: number; slot: number; value: number }
  | { type: "setVolume"; value: number }
  | { type: "setChain"; order: number[] }
  | { type: "showPage"; module: number }
  | { type: "savePreset"; slot: number; name: string }
  | { type: "looperButton"; button: "recPlayDub" | "stop" | "undoRedo" | "clear" }
  | { type: "setLooper"; recLevel?: number; playLevel?: number; sync?: boolean; arMode?: boolean }
  | { type: "setDrum"; playing?: boolean; pattern?: number; level?: number }
  | { type: "setTuner"; on: boolean }
  | ({ type: "setSettings" } & Partial<Settings>)
  | { type: "renameSlot"; kind: SlotKind; slot: number; name: string }
  | {
      type: "startImport";
      request: { kind: SlotKind; slot: number; path: string; optimised: boolean; normalise: boolean };
    }
  | { type: "cancelImport" }
  | { type: "clearImportOutcome" }
  | {
      type: "startRestore";
      request: { path: string; presets: { entry: number; to: number }[]; models: (number | null)[]; settings: boolean };
    }
  | { type: "cancelRestore" }
  | { type: "clearRestoreOutcome" }
  /** Move preset `from` to slot `to` (0-based); the ones in between shift one place. */
  | { type: "movePreset"; from: number; to: number }
  | { type: "setLogFilter"; filter: LogFilter }
  | { type: "clearLog" }
  | { type: "connect"; port: string }
  | { type: "disconnect" }
  | { type: "resync" }
  | { type: "setListenOnly"; on: boolean }
  | { type: "replay"; path?: string; speed?: number }
  | { type: "stopReplay" }
  | { type: "checkUpdates" }
  | { type: "openRelease" }
  | { type: "dismissUpdate" };
