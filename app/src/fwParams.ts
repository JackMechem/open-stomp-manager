// Custom firmware: its blocks, parameters and settings, with the firmware's own names, units,
// ranges and lists. Mirrors open-stomp-firmware (v59): firmware/apps/v7-ui/blocks.h (pages, labels, per-type
// controls, EQ presets), chain.h (the free chain's copies) and main.c (keys[] ranges, skeys[], the LABELS lists, the
// Settings groups_def[] and their g_* tables). Keep in step with them.

import type { ModuleKey } from "./types";

/** How the pedal shows a value (ui.h enum ui_fmt). */
export type Fmt = "tenth" | "pct" | "db" | "ms" | "list" | "hz" | "onoff" | "q" | "lcut" | "hcut" | "cent" | "int" | "fx" | "pan" | "bpm";

export interface FwParam {
  key: string;
  label: string;
  lo: number;
  hi: number;
  fmt: Fmt;
  /** The app's resolution: a value step, or for log controls the number of knob positions. */
  step: number;
  labels?: readonly string[];
  /** fmt "fx" (an effect module's knob, fwModules.ts): its unit ("", "%", "dB", "Hz", "ms", "cents", "semitones", "ratio"). */
  unit?: string;
  /** A log knob whatever its fmt (a module's log taper). */
  log?: boolean;
  /** What a double-click sets (a module's default). */
  def?: number;
  /** fmt "db": the lowest value shows "Off" (it mutes: the Mixer's Guitar). */
  offAtLo?: boolean;
}

const p = (key: string, label: string, lo: number, hi: number, fmt: Fmt, step = 1, labels?: readonly string[]): FwParam => ({ key, label, lo, hi, fmt, step, labels });
const tenth = (key: string, label: string) => p(key, label, 0, 1, "tenth", 0.01);
const pct = (key: string, label: string, hi = 1) => p(key, label, 0, hi, "pct", 0.01);
const db = (key: string, label: string, lo: number, hi: number) => p(key, label, lo, hi, "db", 1);
const hz = (key: string, label: string, lo: number, hi: number) => p(key, label, lo, hi, "hz", 200);
const q = (key: string, label: string) => p(key, label, 0.3, 6, "q", 200);
const list = (key: string, label: string, labels: readonly string[]) => p(key, label, 0, labels.length - 1, "list", 1, labels);
/** A list parameter (index 0..n-1), for rows the app adds (build 83: Path, Output). */
export const listParam = list;
/** A list whose first entry is the value `lo` (Reference A4: 430..450). */
const listFrom = (key: string, label: string, lo: number, labels: readonly string[]) => p(key, label, lo, lo + labels.length - 1, "list", 1, labels);
const onoff = (key: string, label: string) => p(key, label, 0, 1, "onoff");
/** Build 83: a pan, -1 (L 100) .. 0 (C) .. 1 (R 100). */
const pan = (key: string, label: string, def: number): FwParam => ({ ...p(key, label, -1, 1, "pan", 0.05), def });

/* ---- blocks (blocks.h) ---- */

export type BlockId = "gate" | "drive" | "amp" | "cab" | "eq" | "mod" | "delay" | "rev";
/** v58: the extra copies a free chain may hold (main.c chain_name after the eight, os_dsp.h DSP_XKIND order); firmware
 * build 139: a second Amp and Cab. */
export type CopyId = "drive2" | "drive3" | "eq2" | "eq3" | "mod2" | "mod3" | "delay2" | "delay3" | "rev2" | "amp2" | "cab2";
/** v60e: the Wah block: its own kind, no main block among the eight (one, instance 17); build 83: the Split (18). */
export type KindId = BlockId | "wah" | "split";
/** A block in the chain: one of the eight, a copy, the Wah or the Split. */
export type InstId = BlockId | CopyId | "wah" | "split";

export interface FwBlock {
  id: InstId;
  /** Which of the eight it is (a copy: the block it copies; v60e: or the Wah). */
  kind: KindId;
  /** The pedal's name for it (Settings > Footswitches, ui= in the status line). */
  name: string;
  /** The app's colour for the block. */
  module: ModuleKey;
  /** The on/off key. */
  on: string;
  /** The type selector, for blocks with types. */
  type?: FwParam;
  /** The controls of type t (after the Type row). */
  params: (t: number) => FwParam[];
}

export const OD_TYPES = ["Drive", "Red Comp", "RS Comp", "Yellow Dist", "Boost RC", "Boost AC", "Red Drive", "Cruncher", "Face Fuzz", "ST Drive"] as const;
const OD: FwParam[][] = [
  [tenth("drive", "Gain"), tenth("tone", "Tone"), pct("mix", "Blend")],
  [tenth("redcomp_output", "Output"), tenth("redcomp_sens", "Sensitivity")],
  [tenth("rscomp_sustain", "Sustain"), tenth("rscomp_level", "Level")],
  [tenth("ydist_output", "Output"), tenth("ydist_dist", "Distortion")],
  [tenth("boostrc_gain", "Gain"), tenth("boostrc_volume", "Volume"), tenth("boostrc_bass", "Bass"), tenth("boostrc_treble", "Treble")],
  [tenth("boostac_gain", "Gain"), tenth("boostac_volume", "Volume"), tenth("boostac_bass", "Bass"), tenth("boostac_treble", "Treble")],
  [tenth("reddrive_drive", "Drive"), tenth("reddrive_tone", "Tone"), tenth("reddrive_level", "Level")],
  [tenth("crunch_volume", "Volume"), tenth("crunch_tone", "Tone"), tenth("crunch_gain", "Gain")],
  [tenth("fuzz_gain", "Gain"), tenth("fuzz_tone", "Tone"), tenth("fuzz_output", "Output")],
  [tenth("stdrive_volume", "Volume"), tenth("stdrive_gain", "Gain"), tenth("stdrive_filter", "Filter")],
];

export const EQ_TYPES = ["Parametric", "Graphic 6", "Graphic 10"] as const;
/** The Parametric EQ's controls for a key prefix (`eq` or the global EQ's `geq`), in eq_design.h knob order. */
export function parametric(prefix: string): FwParam[] {
  return [
    p(`${prefix}_lcut`, "Low cut", 20, 1000, "lcut", 200),
    db(`${prefix}_bass`, "Bass", -15, 15),
    hz(`${prefix}_bass_hz`, "Bass Hz", 40, 500),
    db(`${prefix}_lmid`, "Low mid", -15, 15),
    hz(`${prefix}_lmid_hz`, "Low mid Hz", 50, 1000),
    q(`${prefix}_lmid_q`, "Low mid Q"),
    db(`${prefix}_mid`, "Mid", -15, 15),
    hz(`${prefix}_mid_hz`, "Mid Hz", 150, 5000),
    q(`${prefix}_mid_q`, "Mid Q"),
    db(`${prefix}_hmid`, "High mid", -15, 15),
    hz(`${prefix}_hmid_hz`, "High mid Hz", 800, 12000),
    q(`${prefix}_hmid_q`, "High mid Q"),
    db(`${prefix}_treble`, "Treble", -15, 15),
    hz(`${prefix}_treble_hz`, "Treble Hz", 1000, 10000),
    p(`${prefix}_hcut`, "High cut", 1000, 20000, "hcut", 200),
    db(`${prefix}_level`, "Level", -12, 12),
  ];
}
const G6: FwParam[] = [
  db("eq6_100", "100 Hz", -12, 12),
  db("eq6_220", "220 Hz", -12, 12),
  db("eq6_500", "500 Hz", -12, 12),
  db("eq6_1k2", "1.2 kHz", -12, 12),
  db("eq6_2k5", "2.5 kHz", -12, 12),
  db("eq6_6k4", "6.4 kHz", -12, 12),
  db("eq6_level", "Level", -12, 12),
];
const G10: FwParam[] = ["31 Hz:31", "62 Hz:62", "125 Hz:125", "250 Hz:250", "500 Hz:500", "1 kHz:1k", "2 kHz:2k", "4 kHz:4k", "8 kHz:8k", "16 kHz:16k"]
  .map((s) => s.split(":"))
  .map(([label, k]) => db(`eq10_${k}`, label, -12, 12))
  .concat([db("eq10_level", "Level", -12, 12)]);
const EQ: FwParam[][] = [parametric("eq"), G6, G10];

export const MOD_TYPES = ["Chorus", "Vibrato", "Flanger", "Phaser", "Uni-Vibe", "Tremolo", "Rotary", "Envelope filter", "Detune"] as const;
const MOD: FwParam[][] = [
  [hz("mod_rate", "Rate", 0.1, 5), pct("mod_depth", "Depth"), pct("mod_mix", "Mix")],
  [hz("vib_rate", "Rate", 0.2, 10), pct("vib_depth", "Depth")],
  [hz("flg_rate", "Rate", 0.05, 5), pct("flg_depth", "Depth"), pct("flg_fb", "Feedback", 0.95), pct("flg_mix", "Mix")],
  [hz("pha_rate", "Rate", 0.05, 5), pct("pha_depth", "Depth"), pct("pha_fb", "Feedback", 0.9), pct("pha_mix", "Mix")],
  [hz("vibe_rate", "Rate", 0.2, 8), pct("vibe_int", "Intensity"), list("vibe_mode", "Mode", ["Chorus", "Vibrato"])],
  [hz("trem_rate", "Rate", 0.5, 15), pct("trem_depth", "Depth"), pct("trem_shape", "Shape")],
  [list("rot_speed", "Speed", ["Slow", "Fast"]), pct("rot_depth", "Depth"), pct("rot_mix", "Mix")],
  [pct("env_sens", "Sensitivity"), pct("env_range", "Range"), pct("env_q", "Resonance"), list("env_mode", "Mode", ["Low-pass", "Band-pass"]), pct("env_mix", "Mix")],
  [p("det_cents", "Detune", 0, 30, "cent", 1), pct("det_mix", "Mix")],
];

export const DELAY_TYPES = ["Digital", "Analog", "Tape", "Mod", "Reverse"] as const;
export const TAP_NOTES = ["1/4", "Dotted 1/8", "1/8", "1/8 triplet", "1/16"] as const;
const TIME = p("delay_ms", "Time", 20, 2000, "ms", 5);
const NOTE = list("delay_note", "Tap note", TAP_NOTES);
/** Build 86: Sync: Tempo (the time is the tempo x Tap note, once there is a tempo) or Own (the Time knob; no Tap note). */
export const SYNC_CHOICES = ["Tempo", "Own"] as const;
const SYNC = list("delay_sync", "Sync", SYNC_CHOICES);
const DELAY: FwParam[][] = [
  [TIME, pct("delay_fb", "Feedback", 0.95), pct("delay_mix", "Mix"), SYNC, NOTE],
  [TIME, pct("ana_fb", "Feedback", 1.05), pct("ana_mix", "Mix"), pct("ana_tone", "Tone"), SYNC, NOTE],
  [TIME, pct("tape_fb", "Feedback", 1.05), pct("tape_mix", "Mix"), pct("tape_wow", "Wow/flutter"), pct("tape_age", "Age"), SYNC, NOTE],
  [TIME, pct("dmod_fb", "Feedback", 0.95), pct("dmod_mix", "Mix"), hz("dmod_rate", "Rate", 0.1, 3), pct("dmod_depth", "Depth"), SYNC, NOTE],
  [TIME, pct("rdly_fb", "Feedback", 0.95), pct("rdly_mix", "Mix"), SYNC, NOTE],
];

export const REV_TYPES = ["Room", "Hall", "Plate", "Spring", "Shimmer"] as const;
const pre = (key: string) => p(key, "Pre-delay", 0, 99, "ms", 1);
const REV: FwParam[][] = [
  [tenth("rev_decay", "Decay"), tenth("rev_tone", "Tone"), pct("rev_mix", "Mix")],
  [tenth("hall_decay", "Decay"), pre("hall_pre"), tenth("hall_tone", "Tone"), pct("hall_mix", "Mix")],
  [tenth("plate_decay", "Decay"), pre("plate_pre"), tenth("plate_tone", "Tone"), pct("plate_mix", "Mix")],
  [tenth("spr_decay", "Decay"), tenth("spr_tone", "Tone"), pct("spr_mix", "Mix")],
  [tenth("shim_decay", "Decay"), pct("shim_amt", "Shimmer"), tenth("shim_tone", "Tone"), pct("shim_mix", "Mix")],
];

const pick = (t: FwParam[][]) => (i: number) => t[i] ?? t[0];

/** v73: the Amp's Engine (key amp_mode) and the Cab's Length (cab_len: an index), as main.c labels them. */
export const AMP_ENGINES = ["Native NAM A2 Lite", "Fitted Filter"] as const;
export const CAB_LENGTHS = ["Full", "43 ms", "21 ms", "11 ms", "5 ms"] as const;

/** In block-id order (blocks.h `blocks[]`, the module buttons, `chain` names). */
export const BLOCKS: (FwBlock & { id: BlockId })[] = [
  { id: "gate", kind: "gate", name: "Gate", module: "gate", on: "gate", params: () => [db("gate_thresh", "Threshold", -80, -20)] },
  { id: "drive", kind: "drive", name: "OD/FX", module: "odfx", on: "drive_on", type: list("od_type", "Type", OD_TYPES), params: pick(OD) },
  {
    id: "amp",
    kind: "amp",
    name: "Amp",
    module: "amp",
    on: "amp",
    // v73: Engine (the pedal shows it only when the model has a fitted filter: FwSound)
    params: () => [list("amp_mode", "Engine", AMP_ENGINES), db("amp_in", "Input", -24, 24), db("amp_out", "Output", -36, 12)],
  },
  {
    id: "cab",
    kind: "cab",
    name: "Cab",
    module: "cab",
    on: "cab",
    // v39: the IR's own low / high cut (12 dB/oct, Off at the ends), apart from the EQ block
    // v73: Length (the pedal labels Full with the IR's own length and lists only shorter ones; it isn't known here)
    params: () => [
      list("cab_len", "Length", CAB_LENGTHS),
      db("cab_level", "Level", -24, 12),
      p("cab_lcut", "Low cut", 20, 1000, "lcut", 200),
      p("cab_hcut", "High cut", 1000, 20000, "hcut", 200),
    ],
  },
  { id: "eq", kind: "eq", name: "EQ", module: "eq", on: "eq", type: list("eq_type", "Type", EQ_TYPES), params: pick(EQ) },
  { id: "mod", kind: "mod", name: "Mod", module: "mod", on: "mod", type: list("mod_type", "Type", MOD_TYPES), params: pick(MOD) },
  { id: "delay", kind: "delay", name: "Delay", module: "delay", on: "delay", type: list("delay_type", "Type", DELAY_TYPES), params: pick(DELAY) },
  { id: "rev", kind: "rev", name: "Reverb", module: "reverb", on: "rev", type: list("rev_type", "Type", REV_TYPES), params: pick(REV) },
];

/* ---- v58: the free chain (chain.h) ---- */

/** Every block the chain may hold, by the pedal's instance number: the eight, then the copies (build 139: amp2, cab2
 * after the Split). */
export const INSTANCES: InstId[] = [...BLOCKS.map((b) => b.id), "drive2", "drive3", "eq2", "eq3", "mod2", "mod3", "delay2", "delay3", "rev2", "wah", "split", "amp2", "cab2"];
/** Firmware build 139: the second Amp and Cab, and Amps and Cabs in the Split's rows. */
export const TWO_AMPS_BUILD = 139;
const newIn139 = (id: InstId) => id === "amp2" || id === "cab2";
/** Build 139: the second Amp and Cab (main.c keys amp2_*, cab2_*): the first's controls on their own keys. */
const AMP2_BLOCK: FwBlock = {
  id: "amp2",
  kind: "amp",
  name: "Amp 2",
  module: "amp",
  on: "amp2",
  params: () => [list("amp2_mode", "Engine", AMP_ENGINES), db("amp2_in", "Input", -24, 24), db("amp2_out", "Output", -36, 12)],
};
const CAB2_BLOCK: FwBlock = {
  id: "cab2",
  kind: "cab",
  name: "Cab 2",
  module: "cab",
  on: "cab2",
  params: () => [
    list("cab2_len", "Length", CAB_LENGTHS),
    db("cab2_level", "Level", -24, 12),
    p("cab2_lcut", "Low cut", 20, 1000, "lcut", 200),
    p("cab2_hcut", "High cut", 1000, 20000, "hcut", 200),
  ],
};
/** v60e: the Wah block (os_dsp.cpp Wah): a model, the pedal's position, mix and level. */
export const WAH_MODELS = ["Classic", "Vintage", "Vocal", "Wide", "Bass"] as const;
export const WAH_BLOCK: FwBlock = {
  id: "wah",
  kind: "wah",
  name: "Wah",
  module: "wah",
  on: "wah",
  type: list("wah_type", "Model", WAH_MODELS),
  params: () => [pct("wah_pos", "Position"), pct("wah_mix", "Mix"), db("wah_level", "Level", -24, 12)],
};
/**
 * Build 83: the Split (os_dsp.h DSP_SPLIT): the blocks right after it with `row_<block>` 1 / 2 are its rows A / B (up
 * to ROW_MAX each), mixed back by its Merge: each row's level and pan (A hard left, B hard right at first). Free
 * chains only, one. Its on and the Merge's levels and pans are per scene; the rows aren't.
 */
export const SPLIT_BLOCK: FwBlock = {
  id: "split",
  kind: "split",
  name: "Split",
  module: "split",
  on: "split",
  params: () => [db("split_lvl_a", "Level A", -60, 12), pan("split_pan_a", "Pan A", -1), db("split_lvl_b", "Level B", -60, 12), pan("split_pan_b", "Pan B", 1)],
};
/** Blocks in each of the Split's rows at most (main.c ROW_MAX). */
export const ROW_MAX = 4;
/** Can a block go in the Split's rows? Not the Gate, nor the Split itself; the Amps and Cabs from firmware build 139
 * (before: one model, one IR). build: the pedal's (unknown: as the newest). */
export const rowOk = (id: InstId, build = Infinity) =>
  !["gate", "split"].includes(kindOf(id)) && (build >= TWO_AMPS_BUILD || !["amp", "cab"].includes(kindOf(id)));
/** Build 83: a block's row key (0 the main chain, 1 row A, 2 row B) and its Stereo / Mono key (main.c ROWK, MONOK). */
export const rowKey = (id: InstId) => `row_${id}`;
export const monoKey = (id: InstId) => `mono_${id}`;
export const PATHS = ["Main", "Row A", "Row B"] as const;
/** The kinds that may play stereo (Mod, Delay, Reverb; OD/FX only with an installed module: FwSound). */
export const stereoKinds: KindId[] = ["drive", "mod", "delay", "rev"];
/** The kinds a free chain's Add list offers (chain.h kind_name order: the eight, then the Wah, then the Split). */
export const ADD_KINDS: FwBlock[] = [...BLOCKS, WAH_BLOCK, SPLIT_BLOCK];
/** Blocks in a free chain at most (DSP_CHAIN). */
export const CHAIN_MAX = 12;
export const kindOf = (id: InstId): KindId => id.replace(/\d$/, "") as KindId;
/** How many of a kind a free chain may hold: one Gate and Wah; three OD/FX, EQ, Mod and Delay; two Reverbs; two Amps
 * and Cabs from firmware build 139 (one before). build: the pedal's (unknown: as the newest). */
export const kindMax = (kind: KindId, build = Infinity) => INSTANCES.filter((i) => kindOf(i) === kind && (build >= TWO_AMPS_BUILD || !newIn139(i))).length;

/**
 * A copy's slot for its type's control i (chain.h xslot): the main block's values in order (OD/FX type 0: Gain,
 * Tone, Blend; the others their od_k row; EQ the type's knobs; Mod / Reverb their row), but a delay's Time is k4 and
 * its Tap note k5 (the type's own values are k0..k3). The EQ's Preset row has no slot (worked out from the values).
 */
function xslot(kind: KindId, params: FwParam[], i: number): number {
  if (kind !== "delay") return i;
  const k = params[i].key;
  return k === "delay_ms" ? 4 : k === "delay_note" ? 5 : k === "delay_sync" ? 6 : i - 1;
}

/** A copy as a block: its type's controls as the main block's, on its own keys (`delay2`, `delay2_type`, `delay2_k0`..). */
function copyBlock(id: CopyId): FwBlock {
  const base = BLOCKS.find((b) => b.id === kindOf(id))!;
  return {
    id,
    kind: base.kind,
    name: `${base.name} ${id.slice(-1)}`,
    module: base.module,
    on: id,
    type: { ...base.type!, key: `${id}_type` },
    params: (t) => base.params(t).map((x, i, all) => ({ ...x, key: `${id}_k${xslot(base.kind, all, i)}` })),
  };
}
const ALL_BLOCKS: FwBlock[] = INSTANCES.map((id) =>
  id === "wah" ? WAH_BLOCK : id === "split" ? SPLIT_BLOCK : id === "amp2" ? AMP2_BLOCK : id === "cab2" ? CAB2_BLOCK
    : BLOCKS.find((b) => b.id === id) ?? copyBlock(id as CopyId),
);
/** A block or copy by its id. */
export const instBlock = (id: InstId): FwBlock => ALL_BLOCKS.find((b) => b.id === id) ?? BLOCKS[0];

/** Firmware build 117 (#57): a setting a Per Preset footswitch can flip. `param` null: a slot (the Amp's model, the
 * Cab's IR: their lists are the pedal's slots). */
export interface FsTarget {
  key: string;
  label: string;
  param: FwParam | null;
}
/** What a Per Preset footswitch can flip, as the pedal's block pages show it: each block's On / Off, its Type and its
 * controls (a main block's for every type; a copy's for the type it has now, `typeOf(<copy>_type)`), the Amp's model
 * and the Cab's IR. */
export function fsMapTargets(typeOf: (key: string) => number): FsTarget[] {
  const out: FsTarget[] = [];
  const add = (key: string, label: string, param: FwParam | null) => {
    if (!out.some((t) => t.key === key)) out.push({ key, label, param });
  };
  for (const id of INSTANCES) {
    const b = instBlock(id);
    add(b.on, `${b.name}: On / Off`, onoff(b.on, "On / Off"));
    if (id === "amp") add("amp_model", "Amp: Model", null);
    if (id === "cab") add("cab_ir", "Cab: IR", null);
    if (id === "amp2") add("amp2_model", "Amp 2: Model", null);   // (firmware build 139)
    if (id === "cab2") add("cab2_ir", "Cab 2: IR", null);
    if (b.type) add(b.type.key, `${b.name}: ${b.type.label}`, b.type);
    const copy = id !== b.kind && id !== "wah" && id !== "split";
    const types = copy ? [typeOf(b.type?.key ?? "")] : (b.type?.labels ?? [""]).map((_, i) => i);
    for (const t of types) {
      const tn = !copy && b.type && types.length > 1 ? ` ${b.type.labels?.[t] ?? ""}` : "";
      for (const x of b.params(t)) add(x.key, `${b.name}${tn}: ${x.label}`, x);
    }
  }
  return out;
}

/**
 * The names the pedal shows (chain.h names_update): "Delay", or "Delay 1", "Delay 2" while more than one is in the
 * chain (numbered in instance order); a copy out of the chain keeps its own number.
 */
export function instNames(inChain: InstId[]): Record<InstId, string> {
  const out = {} as Record<InstId, string>;
  INSTANCES.forEach((id, b) => {
    const kind = kindOf(id);
    const name = instBlock(kind).name;
    const same = INSTANCES.filter((x) => kindOf(x) === kind && inChain.includes(x));
    const copy = b >= BLOCKS.length && kind !== "wah" && kind !== "split";   // (v60e: the Wah is no copy: one, never numbered)
    if (same.length <= 1 && !copy) out[id] = name;
    else if (same.length > 1 && inChain.includes(id)) out[id] = `${name} ${same.indexOf(id) + 1}`;
    else out[id] = copy ? `${name} ${id.slice(-1)}` : `${name} 1`;
  });
  return out;
}

/** The block a free chain's Add takes for a kind (chain.h chain_add): the kind's own block, else its first copy out. */
export function nextOfKind(kind: KindId, inChain: InstId[], build = Infinity): InstId | null {
  return INSTANCES.find((x) => kindOf(x) === kind && !inChain.includes(x) && (build >= TWO_AMPS_BUILD || !newIn139(x))) ?? null;
}

/**
 * The list parameters that pick a saved slot (0..n-1) or the last USB upload (n): n is the pedal's slot count,
 * the length of its `slots` reply (50 before v38, 100 from v38).
 */
export const SLOT_PICKERS = { amp: "amp_model", cab: "cab_ir", amp2: "amp2_model", cab2: "cab2_ir" } as const;
/** The status line's loaded model / IR for each Amp and Cab (build 139: nam2= / ir2=, while in the chain). */
export const SLOT_LOADED = { amp: "nam", cab: "ir", amp2: "nam2", cab2: "ir2" } as const;
export type SlotBlock = keyof typeof SLOT_PICKERS;
export const isSlotBlock = (id: InstId): id is SlotBlock => id in SLOT_PICKERS;
/** Build 92: the preset's own volume (a preset key, not per scene: the pedal's Preset page, Volume), apart from the
 * master knob; it also scales the USB Processed record. Old presets: 0 dB. */
/** Firmware build 122 (#64): the preset's Follow Global (0: on, the global maps only; 1: its own entries take over for
 * their CC or expression slot). Absent before: a preset's entries always took over. */
export const MAP_OWN = "map_own";
export const PRESET_VOLUME: FwParam = { ...p("p_vol", "This preset", -24, 12, "db", 0.5), def: 0 };
/** Firmware #98 (build 163): an Amp's Normalize (its model's level from the file's; `nz=` in the status line, set with
 * `normalize`, not a preset key). The block view gives it the key nz1 / nz2. */
export const NORMALIZE: FwParam = { ...p("nz", "Normalize", -24, 24, "db", 0.5), def: 0 };
export const PRESETS = 100;
export const PRESET_NAME_MAX = 23;

/** Every preset parameter key (main.c keys[]; 156 from v39, 250 from v58), for the consistency test. */
export function allKeys(): string[] {
  const out: string[] = [];
  for (const b of ALL_BLOCKS) {
    out.push(b.on);
    if (b.type) out.push(b.type.key);
    const n = b.type ? b.type.hi + 1 : 1;
    for (let t = 0; t < n; t++) for (const x of b.params(t)) if (!out.includes(x.key)) out.push(x.key);
  }
  out.push("amp_model", "cab_ir", "amp2_model", "cab2_ir", "chain_free", PRESET_VOLUME.key, MAP_OWN);
  for (const id of INSTANCES) out.push(`pos_${id}`);
  // build 83: the Split's row keys and the Stereo / Mono keys
  for (const id of INSTANCES) if (rowOk(id) && kindOf(id) !== "wah" || id === "wah") out.push(rowKey(id));
  for (const id of INSTANCES) if (stereoKinds.includes(kindOf(id))) out.push(monoKey(id));
  return out;
}

/* ---- EQ presets (blocks.h eqp_*): knob values in eq_design.h order; "Custom" (the pedal's entry 0) left out ---- */

export interface EqPreset {
  name: string;
  values: number[];
}
const presets = (names: string[], rows: number[][]): EqPreset[] => names.map((name, i) => ({ name, values: rows[i] }));
export const EQ_PRESETS: EqPreset[][] = [
  presets(
    ["Flat", "Mid scoop", "Mid boost", "Bright", "Warm", "Tight lows", "Clear lows", "Bass growl", "Slap", "Presence", "Air", "Lo-fi"],
    [
      [20, 0, 100, 0, 250, 1, 0, 800, 0.9, 0, 2500, 1, 0, 3000, 20000, 0],
      [30, 3, 100, 0, 250, 1, -6, 600, 0.7, 0, 2500, 1, 3, 3000, 20000, 0],
      [60, 0, 100, 0, 250, 1, 5, 800, 1.0, 0, 2500, 1, 0, 3000, 20000, -2],
      [20, 0, 100, 0, 250, 1, 0, 800, 0.9, 2, 2500, 1, 5, 4000, 20000, -1],
      [20, 2, 120, 0, 250, 1, 0, 800, 0.9, 0, 2500, 1, -4, 3000, 8000, 0],
      [80, 0, 100, -3, 250, 1.2, 0, 800, 0.9, 0, 2500, 1, 0, 3000, 20000, 0],
      [40, 0, 100, -5, 300, 1.4, 0, 800, 0.9, 0, 2500, 1, 0, 3000, 20000, 1],
      [40, 2, 80, 0, 250, 1, 4, 700, 1.2, 3, 2500, 1.2, 0, 3000, 10000, -2],
      [30, 4, 80, 0, 250, 1, -5, 500, 0.9, 4, 3000, 1.0, 3, 5000, 20000, -1],
      [20, 0, 100, 0, 250, 1, 0, 800, 0.9, 4, 3500, 1.2, 0, 3000, 20000, -1],
      [40, 0, 100, 0, 250, 1, 0, 800, 0.9, 0, 2500, 1, 4, 8000, 20000, 0],
      [400, 0, 100, 0, 250, 1, 6, 1000, 0.7, 0, 2500, 1, 0, 3000, 3000, -3],
    ],
  ),
  presets(
    ["Flat", "Mid scoop", "Mid boost", "Bright", "Warm", "Bass boost", "Presence", "Lo-fi"],
    [
      [0, 0, 0, 0, 0, 0, 0],
      [4, 2, -4, -2, 3, 4, -1],
      [-2, 1, 4, 4, 1, -1, -2],
      [0, 0, 0, 1, 3, 5, -1],
      [3, 2, 0, -1, -3, -5, 0],
      [5, 3, 0, 0, 0, 0, -2],
      [0, 0, -1, 2, 5, 2, -1],
      [-12, -6, 3, 5, -6, -12, -2],
    ],
  ),
  presets(
    ["Flat", "Mid scoop", "Mid boost", "Bright", "Warm", "Bass boost", "Rumble cut", "Presence", "Lo-fi"],
    [
      [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
      [2, 4, 3, 0, -4, -4, 0, 3, 4, 2, -1],
      [-4, -2, 0, 2, 4, 4, 2, 0, -2, -4, -2],
      [0, 0, 0, 0, 0, 0, 2, 4, 5, 4, -1],
      [0, 2, 3, 2, 0, -1, -2, -4, -6, -8, 0],
      [3, 5, 4, 1, 0, 0, 0, 0, 0, 0, -2],
      [-12, -8, -2, 0, 0, 0, 0, 0, 0, 0, 0],
      [0, 0, 0, 0, -1, 0, 3, 5, 2, 0, -1],
      [-12, -12, -8, -2, 2, 5, 3, -4, -12, -12, -2],
    ],
  ),
];
export const GEQ_PRESETS: EqPreset[] = presets(
  ["Flat", "Rumble cut", "Rumble + fizz cut", "Boomy room", "Bright room", "Headphones", "Small speaker"],
  [
    [20, 0, 100, 0, 250, 1, 0, 800, 0.9, 0, 2500, 1, 0, 3000, 20000, 0],
    [40, 0, 100, 0, 250, 1, 0, 800, 0.9, 0, 2500, 1, 0, 3000, 20000, 0],
    [40, 0, 100, 0, 250, 1, 0, 800, 0.9, 0, 2500, 1, 0, 3000, 10000, 0],
    [30, 0, 100, -4, 150, 1.4, 0, 800, 0.9, 0, 2500, 1, 0, 3000, 20000, 0],
    [20, 0, 100, 0, 250, 1, 0, 800, 0.9, 0, 2500, 1, -3, 4000, 12000, 0],
    [20, 0, 100, -2, 250, 1, 0, 800, 0.9, 0, 2500, 1, -2, 7000, 20000, 0],
    [70, -3, 120, 0, 250, 1, 0, 800, 0.9, -2, 3000, 1, 0, 3000, 20000, 0],
  ],
);

/** The preset whose values these are (status values have 3 decimals, cut, not rounded), or null: Custom. */
export function matchEqPreset(list: EqPreset[], values: (number | null)[]): string | null {
  for (const pr of list) {
    if (pr.values.every((v, i) => values[i] != null && Math.abs(values[i]! - v) <= 0.002 + 1e-5 * Math.abs(v))) return pr.name;
  }
  return null;
}

/* ---- settings (main.c skeys[], grouped like groups[]) ---- */

export const BLOCK_NAMES = BLOCKS.map((b) => b.name);
/** Settings > Footswitches > Stomp: left / right, the jobs of Stomp mode (main.c lab_fs; scenes from v42, looper v45). */
export const FOOTSWITCH_ACTIONS = [
  "Previous preset",
  "Next preset",
  ...BLOCK_NAMES.map((n) => `${n} on/off`),
  "Tap tempo",
  "Previous scene",
  "Next scene",
  ...[1, 2, 3, 4].map((n) => `Scene ${n}`),
  "Looper: rec / play / dub",
  "Looper: stop / play",
  // firmware build 115 (#48): the copies (the block Home shows by that name) and the Wah; build 117 (#57): Per Preset
  ...["OD/FX 2", "OD/FX 3", "EQ 2", "EQ 3", "Mod 2", "Mod 3", "Delay 2", "Delay 3", "Reverb 2", "Wah"].map((n) => `${n} on/off`),
  "Per Preset",
];
/** Build 117: the Stomp job whose setting the loaded preset says (FwSettings: Per Preset footswitches). */
export const FS_PER_PRESET = FOOTSWITCH_ACTIONS.indexOf("Per Preset");
/** Firmware build 124 (#66): a pedal's footswitch's Action (pedals.h lab_pact; settings pj / pk): Next State, Toggle
 * Controls, the footswitch jobs before Per Preset, then Tuner, Footswitch mode. */
export const PEDAL_ACTIONS = ["Next State", "Toggle Controls", ...FOOTSWITCH_ACTIONS.slice(0, FS_PER_PRESET), "Tuner", "Footswitch mode"];
/** Settings > Footswitches > Mode (main.c lab_fs_mode; status `fs_mode=`). */
export const FOOTSWITCH_MODES = ["Presets", "Scenes", "Stomp", "Looper"] as const;
/** Tap both / Hold both (main.c lab_both). */
const BOTH = ["Next mode", "Tuner", "Nothing"];
/** Settings > Footswitches > Looper: how the looper is reached (v46b, main.c lab_loop_via). */
const LOOP_VIA = ["EQ + Mod buttons", "Footswitch cycle", "Both"];
/** The drum machine's patterns (v51, dsp/drums.c pats[]), in order: Settings > Drums > Pattern. */
export const DRUM_PATTERNS = ["Metronome", "Rock", "Rock 16ths", "Pop", "Half-time", "Funk", "Disco", "Hip-hop", "Metal",
  "Shuffle", "Blues 12/8", "Waltz", "Country", "Reggae", "Bossa nova"] as const;
/** The looper's states (v45, status `loop=`). */
export const LOOP_STATES: Record<string, string> = { empty: "Empty", rec: "Recording", play: "Playing", dub: "Overdubbing", stop: "Stopped", arm: "Armed" };
/** Build 140: the looper's undo levels, half speed / reverse, stop modes, synced and armed starts, WAV files. */
export const LOOPER_BUILD = 140;
/** A looper time from the status line (`loop_len_ms=`, `loop_pos_ms=`): "12.3 s". */
export const loopSeconds = (ms: number | null) => (ms == null ? "—" : `${(ms / 1000).toFixed(1)} s`);
/** Bluetooth MIDI's states (v47, status `ble=`). */
export const BLE_STATES: Record<string, string> = { off: "Off", start: "Starting", ready: "Ready (not connected)", linked: "Connected" };
/** Scenes per preset (main.c SCENES). */
export const SCENES = 4;
/** Values a preset record holds (presets.h PRESET_MAX): scenes 2..4 share what keys[] leaves. */
export const PRESET_VALUES = 200;

export interface FwSetting extends FwParam {
  /** The pedal's list of themes (`themes`) instead of fixed labels. */
  themes?: boolean;
  /** Shown only when the pedal reports it (a setting newer builds have). */
  newer?: boolean;
  /** Firmware issue #49: shown like this only when the pedal reports `needs`; else as `fallback` (the same key, as
   * older builds have it). */
  needs?: string;
  fallback?: FwSetting;
  /** Build 104: one switch of a setting that packs several (bit `bit` of the value: midi_send, midi_ports). */
  bit?: number;
  /** The New Interface's own, on firmware without shells: with shells it is one of them (FwShells.tsx), and `when`
   * new_ui means a shell other than Original. */
  newUi?: boolean;
  /** Shown only while another setting is on (value 1) or off (0; also when the pedal doesn't have it). */
  when?: [key: string, value: 0 | 1];
}
/** A switch stored as bit `bit` of `key` (shown only when the pedal reports the key). */
const bitOf = (key: string, bit: number, label: string): FwSetting => ({ ...onoff(key, label), bit, newer: true });

/**
 * A line under a setting whose name, kept as the pedal shows it, doesn't say enough by itself (wording from the
 * firmware's user guide, Settings page).
 */
export const SETTING_HINTS: Record<string, string> = {
  new_ui: "Other screens for Home, the blocks and the lists. Settings stays the same",
  scheme: "Auto follows the Theme",
  ui_font: "Auto: the style's own (Aeon and Lofi: Pixel, the others: Smooth)",
  ask_edits: "Another preset over unsaved edits: only when asked for twice",
  fs_mode: "What the footswitches do now: step presets, switch scenes, switch blocks (Stomp) or run the looper",
  fs_both_tap: "What tapping both footswitches together does",
  fs_both_hold: "What holding both footswitches together does",
  fs_hold_time: "How long a hold is, for Hold both and the looper's holds",
  fs_cyc_presets: "Tap both includes Presets mode in its cycle",
  fs_cyc_scenes: "Tap both includes Scenes mode in its cycle",
  fs_cyc_stomp: "Tap both includes Stomp mode in its cycle",
  loop_via: "What takes the footswitches to Looper mode",
  loop_stop: "How Stop ends a playing loop: at once, fading out over 2 s, or at the loop's end",
  loop_auto: "When you play: the press arms the looper and recording starts with the first note",
  loop_sync: "With the drums: recordings start and end on a bar; stopped drums count a bar in",
  loop_decay: "Overdubbing: the loop a little quieter each lap, so old layers fade away",
  loop_undo: "Several levels: each undo goes back one more; Last layer only: as before build 140",
  fs_to_scenes: "Picking a preset switches the footswitches to its scenes",
  fs_left: "The left footswitch's job in Stomp mode",
  fs_right: "The right footswitch's job in Stomp mode",
  fs_wrap: "Stepping past the last preset goes back to the first",
  boot_preset: "The preset loaded when the pedal turns on",
  fs_lights: "Off leaves the footswitch lights dark (the tuner still uses them)",
  fs_col_mode: "Each mode in its own colour, or all yellow",
  fs_off_dim: "A switch with nothing to do: dark, or dimly lit",
  module_btn: "What a block's button on the pedal does",
  ovl_guard: "A block you switch on stays off if the processor would pass 92%",
  ovl_grace: "For 1.5 s after a preset change, the first overload only mutes briefly",
  ovl_auto: "After an overload: make the Amp and Cab lighter first, switch blocks off, or only say so",
  ovl_warn: "A message when the load stays above 92%, before the pedal starts dropping out",
  ovl_limit: "The load the Overload guard keeps a block off at; lower keeps more headroom",
  ovl_grace_t: "How long after a preset change the first overload only mutes briefly",
  ovl_delay: "How long overloads go on before Overload protection acts; until then the pedal only drops out briefly",
  ovl_warn_t: "How long the load stays above 92% before the DSP limit warning",
  bright: "Darkens the pedal's picture, for dark stages",
  dsp_blocks: "What each block takes of the processor, on its tile and its page",
  wah_fixed: "Fixed chains hold the Wah block too",
  tails: "What delay repeats and reverb tails do when another preset loads",
};

export interface SettingsGroup {
  title: string;
  /** "geq": the Global EQ page; "info": the Info page; "reset": Reset all settings; "drums": Start / Stop before its
   * settings. */
  page?: "geq" | "info" | "reset" | "cc" | "buttons" | "drums" | "exp" | "footswitches";
  settings: FwSetting[];
  /** v62: only on these pedals (status `model=`: 1 the full Dual Stomp, 2 the Lite, 3 the Tiny Stomp). */
  models?: number[];
  /** v62: not on these pedals (the Tiny: no such buttons, no footswitch lights). */
  notModels?: number[];
  /** v62: only while the pedal has an expression pedal in use (status `exp=` starting 1: expr.h exp_here). */
  exp?: boolean;
  /** Only when the pedal reports this setting (a group newer builds have). */
  needs?: string;
}

/** v62: does the connected pedal show this group (buttons.h groups_order)? Model unknown (0 or no `model=`: older
 * firmware, or not connected yet): every group, as before. `exp`: the status line's `exp=` first field, null if none. */
export function groupShown(g: SettingsGroup, model: number, exp: string | null): boolean {
  if (!model) return true;
  if (g.models && !g.models.includes(model)) return false;
  if (g.notModels?.includes(model)) return false;
  return !g.exp || exp == null || exp === "1" || model === 1;   // v62d: always on the full Dual Stomp (its Off hid the switch)
}

/** The expression pedal's button (v60), or a footswitch in the Tiny Stomp's Exp / Ctrl jack (build 122). */
const EXP_JOBS = ["Switch A / B", "Tuner", "Tap tempo", "Previous preset", "Next preset", "Previous scene", "Next scene", "Footswitch mode", "Looper", "Nothing"];

/** As the pedal shows them (v56: the most used first; Display > Settings order: As before = v55's). */
/** The footswitch lights' colours (v57, lights.h fs_pal: blue and yellow LEDs mixed). */
export const FS_COLOURS = ["Yellow", "Blue", "White", "Light blue", "Warm white"] as const;

/** Build 92: Settings > Display > Level meters (also on the Mixer). */
const LEVEL_METERS: FwSetting = { ...onoff("meters", "Level meters"), newer: true };
/** Build 92: the Mixer's levels (the pedal's Settings > Mixer rows after This preset): the guitar (the chain's output to
 * the jacks; -40: Off, muted), playback, the loop and the drums. */
export const MIXER_SETTINGS: FwSetting[] = [
  { ...db("mix_gtr", "Guitar", -40, 6), offAtLo: true, newer: true },
  p("play_level", "Playback", 0, 1, "pct", 0.05),
  db("loop_level", "Looper", -12, 6),
  db("dr_level", "Drums", -24, 6),
  LEVEL_METERS,
];

/* The New Interface (firmware #101, 1.2.2): its styles (saved by number: 2 is not one) and colours, as on the pedal */
const UI_STYLES = ["Aeon", "Lofi", "", "Brutal", "Soft", "Glass"];
const UI_COLOURS = [
  "Auto",
  "Obsidian Cyan",
  "Studio Amber",
  "OLED Mono",
  "Emerald Stage",
  "Midnight Violet",
  "Cozy CRT",
  "Abyssal Gold",
  "Tokyo Neon",
  "Tokyo Night",
  "Cyber Lime",
  "Daylight Pure",
  "Tweed Paper",
  "E-Ink Mono",
  "Studio Mint",
  "Lavender Mist",
  "Rose Quartz",
  "Porcelain",
  "Solarized Light",
  "Braun Lab",
  "Retro LCD",
];

export const SETTINGS_GROUPS: SettingsGroup[] = [
  {
    title: "Footswitches",
    page: "footswitches",
    settings: [
      list("fs_mode", "Mode", FOOTSWITCH_MODES),
      list("fs_both_tap", "Tap both", BOTH),
      list("fs_both_hold", "Hold both", BOTH),
      list("fs_hold_time", "Hold time", ["0.5 s", "0.8 s", "1.2 s"]),
      onoff("fs_cyc_presets", "Cycle: Presets"),
      onoff("fs_cyc_scenes", "Cycle: Scenes"),
      onoff("fs_cyc_stomp", "Cycle: Stomp"),
      list("loop_via", "Looper", LOOP_VIA),
      onoff("fs_to_scenes", "After a preset: Scenes"),
      list("fs_left", "Stomp: left", FOOTSWITCH_ACTIONS),
      list("fs_right", "Stomp: right", FOOTSWITCH_ACTIONS),
      onoff("fs_wrap", "Wrap around"),
      list("boot_preset", "At power-on", ["Last used", "First saved", "None"]),
    ],
  },
  // build 92: the levels side by side (also the Manager's Mixer page, with This preset's volume); their rows in Audio,
  // Looper, Drums and USB stay
  { title: "Mixer", needs: "mix_gtr", settings: MIXER_SETTINGS },
  // v62: the Tiny Stomp's knob menu (main.c g_menuset), right after Footswitches as the pedal shows it
  {
    title: "Menu",
    models: [3],
    settings: [
      list("knob_menu", "Open the menu", ["Icon and hold", "Icon on Home", "Hold on Home"]),
      list("knob_fs", "Footswitches in menus", ["As on Home", "Left: back, right: Home", "Left: back, right: press"]),
      // build 111: the knob pressed twice fast on Home opens the menu
      { ...onoff("knob_dbl", "Double press opens it"), newer: true },
    ],
  },
  {
    title: "Footswitch lights",
    notModels: [3],
    settings: [
      onoff("fs_lights", "Lights"),
      list("fs_col_mode", "Colours", ["By mode", "Yellow (as before)"]),
      list("fs_col_pre", "Presets colour", FS_COLOURS),
      list("fs_col_scn", "Scenes colour", FS_COLOURS),
      list("fs_col_stomp", "Stomp colour", FS_COLOURS),
      list("fs_col_loop", "Looper colour", FS_COLOURS),
      list("fs_loop_col", "Looper lights", ["Mode colour", "By state (what each switch does; dim: what a press will do)"]),
      list("fs_tun_col", "Tuner lights", ["Yellow", "Colours (flat blue, sharp yellow, in tune white)"]),
      list("fs_bright", "Brightness", ["Full", "Half", "Low"]),
      list("fs_off_dim", "Unlit lights", ["Off", "Dim"]),
    ],
  },
  { title: "Buttons", page: "buttons", notModels: [3], settings: [list("module_btn", "Block buttons", ["Open the page", "Switch on/off"])] },
  // v59: This preset's chain (Fixed / Free) and Clear the chain moved to the pedal's Preset page (here: Sound › Signal Chain)
  {
    title: "Chain",
    settings: [
      onoff("ovl_guard", "Overload guard"),
      { ...list("ovl_limit", "Guard: limit", ["80%", "85%", "88%", "90%", "92%", "95%"]), newer: true },
      onoff("ovl_grace", "Overload: wait after switch"),
      { ...list("ovl_grace_t", "Wait: length", ["0.5 s", "1 s", "1.5 s", "2 s", "3 s"]), newer: true },
      onoff("wah_fixed", "Wah in fixed chains"),
      // firmware build 88 (#1): delay repeats and reverb tails at a preset change
      { ...list("tails", "Tails across presets", ["Ring out", "Cut", "As before"]), newer: true },
    ],
  },
  // v73: what a new preset's Amp and Cab, or one added to a free chain, start with
  {
    title: "Amp and Cab",
    needs: "def_amp_mode",
    settings: [
      list("def_amp_mode", "New Amp: Engine", AMP_ENGINES),
      list("def_cab_len", "New Cab: Length", CAB_LENGTHS),
      // firmware #98 (build 163): how loud Learn Normalize sets models; changed, every normalized model moves with it
      { ...p("nz_level", "Normalize level", -12, 12, "db", 0.5), newer: true },
    ],
  },
  // v60: the full Dual Stomp's expression pedal (Calibrate and the live position: on the pedal, Settings › Expression pedal);
  // v62: shown, as on the pedal, only while it reports one in use
  {
    title: "Expression pedal",
    exp: true,
    notModels: [3],
    page: "exp",
    settings: [
      list("exp_en", "Expression pedal", ["Auto (the full Dual Stomp)", "Off", "On"]),
      list("exp_slot", "Now on", ["Slot A", "Slot B"]),
      list("exp_btn", "Pedal button", EXP_JOBS),
      p("exp_lo", "Heel end (raw reading)", 0, 4095, "int", 16),
      p("exp_hi", "Toe end (raw reading)", 0, 4095, "int", 16),
    ],
  },
  // firmware build 122 (#63): the Tiny Stomp's Exp / Ctrl jack: an expression pedal or a footswitch (always shown there,
  // as on the pedal). Older Tiny builds report none of these: the group shows nothing to set.
  {
    title: "Expression pedal",
    models: [3],
    page: "exp",
    needs: "exp_wire",
    settings: [
      list("exp_en", "Exp / Ctrl jack", ["Auto", "Off", "Expression", "Footswitch"]),
      list("exp_wire", "Wiring", ["Auto", "Tip (Roland, Boss, M-Audio)", "Ring (Yamaha, Korg)"]),
      list("exp_btn", "Footswitch", EXP_JOBS),
      list("exp_btn2", "Footswitch 2 (ring)", EXP_JOBS),
      p("exp_lo", "Heel end (raw reading)", 0, 4095, "int", 16),
      p("exp_hi", "Toe end (raw reading)", 0, 4095, "int", 16),
    ],
  },
  {
    title: "Looper",
    settings: [
      list("loop_pos", "Position", ["After the effects", "Before the effects"]),
      list("loop_after", "After recording", ["Play", "Overdub"]),
      db("loop_level", "Loop level", -12, 6),
      onoff("loop_page", "Buttons open the Looper page"),
      list("loop_keep", "Footswitches run the looper", ["On its page only", "Until switched off"]),
      onoff("loop_start", "Opening the Looper page starts Looper mode"),
      { ...list("loop_stop", "Stop", ["Immediate", "Fade out", "End of loop"]), newer: true },
      { ...list("loop_auto", "Record starts", ["On press", "When you play"]), newer: true },
      { ...onoff("loop_sync", "Sync to drums"), newer: true },
      { ...list("loop_decay", "Overdub decay", ["Off", "1 dB a lap", "2 dB a lap", "3 dB a lap", "6 dB a lap"]), newer: true },
      { ...list("loop_undo", "Undo", ["Several levels", "Last layer only"]), newer: true },
    ],
  },
  {
    title: "Drums",
    page: "drums",
    settings: [
      list("dr_pat", "Pattern", DRUM_PATTERNS),
      p("dr_bpm", "Tempo", 40, 240, "bpm", 1),
      db("dr_level", "Level", -24, 6),
      onoff("dr_tap", "Tempo follows tap"),
      list("dr_via", "Delay + Reverb buttons", ["Start / stop drums", "Their blocks only"]),
      onoff("dr_page", "Buttons open the Drums page"),
      onoff("dr_start", "Opening the Drums page starts them"),
    ],
  },
  {
    title: "Tuner",
    settings: [
      list("tuner_out", "Output while tuning", ["Dry signal (DI)", "Mute"]),
      listFrom("tuner_ref", "Reference A4", 430, Array.from({ length: 21 }, (_, i) => `${430 + i} Hz`)),
    ],
  },
  { title: "Global EQ", page: "geq", settings: [onoff("geq", "Global EQ"), ...parametric("geq")] },
  {
    title: "Display",
    settings: [
      { ...list("theme", "Theme", []), themes: true },
      { ...p("bright", "Screen brightness", 0.1, 1, "pct", 0.05), newer: true },
      list("name_size", "Preset name size", ["Auto", "Large", "Medium"]),
      list("tiles", "Chain tiles show", ["Setting", "On / Off", "Name only"]),
      onoff("fs_bar", "Footswitch bar"),
      onoff("show_dsp", "DSP load"),
      { ...onoff("dsp_blocks", "DSP on blocks"), newer: true },
      // build 92: level bars on Home's tiles, the Mixer and a block's page (and lv= / lvb= in the status line)
      LEVEL_METERS,
      list("battery", "Battery", ["% in the icon", "Icon", "%", "Icon and % (as before)"]),
      list("edited_mark", "Edited mark", ["* by the name", "The word (as before)"]),
      list("msg_time", "Message time", ["1 s", "1.5 s", "3 s", "5 s"]),
      list("show_scenes", "Scenes on Home", ["Always", "When the preset has them"]),
      // firmware #79 (build 142): the Performance Home and block icons
      { ...list("home_view", "Home screen", ["Performance", "Chain (as before)"]), newer: true, when: ["new_ui", 0] },
      { ...list("home_view", "Home screen", ["Performance", "Chain", "Live"]), newer: true, when: ["new_ui", 1] },
      { ...list("tile_names", "Tile labels", ["Icons", "Names (as before)"]), newer: true },
      { ...list("block_dials", "Block controls", ["Dials", "Sliders"]), newer: true },
      { ...list("dial_pos", "Dial position", ["Top", "Bottom"]), newer: true, when: ["new_ui", 0] },
      { ...onoff("new_ui", "Use New Interface"), newer: true, newUi: true },
      { ...list("ui_style", "New Interface: Style", UI_STYLES), newer: true, when: ["new_ui", 1], newUi: true },
      { ...list("scheme", "New Interface: Colours", UI_COLOURS), newer: true, when: ["new_ui", 1], newUi: true },
      { ...list("ui_font", "New Interface: Font", ["Auto", "Pixel", "Smooth"]), newer: true, when: ["new_ui", 1], newUi: true },
      { ...onoff("ask_edits", "Ask before losing edits"), newer: true, when: ["new_ui", 1] },
      list("lcd_whole", "Screen updates", ["Faster", "Whole frames"]),
      onoff("dcache", "CPU data cache"),
      list("set_order", "Settings order (on the pedal)", ["Most used first", "As before"]),
    ],
  },
  {
    title: "Knob and lists",
    settings: [
      list("knob_rev", "Knob direction", ["Normal", "Reversed"]),
      list("accel", "Fast turning", ["Off", "Normal", "High"]),
      list("hold_move", "Hold to move a block", ["Off", "0.3 s", "0.5 s", "0.8 s", "1.2 s"]),
      list("list_load", "Preset list loads", ["On press", "As you turn"]),
      // firmware #79 (build 148): turning the knob on the Performance Home
      { ...list("turn_load", "Turning on Home loads", ["Where you stop", "Each one (as before)"]), newer: true },
      list("list_hold", "List settings", ["Press opens the list", "Hold opens the list"]),
    ],
  },
  {
    title: "Audio",
    settings: [
      db("in_trim", "Input trim", -12, 12),
      // firmware issue #49: three choices (1 was On, now Lighten first); older builds: on / off
      {
        ...list("ovl_auto", "Overload protection", ["Off", "Lighten first", "Switch blocks off"]),
        needs: "ovl_warn",
        fallback: onoff("ovl_auto", "Overload protection"),
      },
      { ...list("ovl_delay", "Protection: act after", ["At once", "0.5 s", "1 s", "2 s", "3 s"]), newer: true },
      { ...onoff("ovl_warn", "DSP limit warning"), newer: true },
      { ...list("ovl_warn_t", "Warning: after", ["1 s", "2 s", "3 s", "5 s", "10 s"]), newer: true },
      onoff("monitor", "Pedal sound to outputs"),
      // build 77: Mono sends the sum to both outputs (as before); Stereo keeps a stereo effect's two sides apart
      { ...list("out_stereo", "Output", ["Mono", "Stereo"]), newer: true },
    ],
  },
  {
    title: "MIDI",
    settings: [
      list("midi_ch", "Receive on", ["All channels", ...Array.from({ length: 16 }, (_, i) => `Channel ${i + 1}`)]),
      // build 104: a channel to send on (0: the receive channel; All channels sends on 1)
      { ...list("midi_tx", "Send on", ["Receive channel", ...Array.from({ length: 16 }, (_, i) => `Channel ${i + 1}`)]), newer: true },
      { ...list("pc_off", "PC offset", ["PC 0 = Preset 1", "PC 1 = Preset 1"]), newer: true },
      onoff("midi_clock", "Clock sets the tempo"),
      // build 86: a Delay on Sync: Tempo takes the tempo at a load, or (as before) plays its saved time until the next tap
      { ...list("dly_keep", "Delays at a load", ["Take the tempo", "Keep saved time"]), newer: true },
      onoff("midi_out", "Send the pedal's changes"),
      // build 104: each message the pedal sends, and the ports (main.c s_mo, s_mport: stored packed)
      bitOf("midi_send", 0, "Send: Program change"),
      bitOf("midi_send", 1, "Send: Scenes (CC 69)"),
      bitOf("midi_send", 2, "Send: Blocks (CC 80–87)"),
      bitOf("midi_send", 3, "Send: Tuner (CC 68)"),
      bitOf("midi_send", 4, "Send: Tap tempo (CC 64)"),
      bitOf("midi_send", 5, "Send: MIDI clock"),
      bitOf("midi_send", 6, "Send: Mapped CCs"),
      bitOf("midi_ports", 0, "USB MIDI"),
      bitOf("midi_ports", 1, "Bluetooth MIDI"),
      bitOf("midi_ports", 2, "MIDI thru"),
    ],
  },
  { title: "MIDI CCs", page: "cc", settings: [list("cc_into", "MIDI learn on the pedal adds to", ["The global map", "This preset"])] },
  {
    title: "Bluetooth",
    settings: [onoff("ble", "Bluetooth"), onoff("bt_audio", "Bluetooth audio")],
  },
  {
    title: "USB",
    settings: [
      list("rec_src", "Record", ["Processed", "Dry (DI)", "Both (L/R)"]),
      db("rec_db", "Record level", -12, 12),
      p("play_level", "Playback level", 0, 1, "pct", 0.05),
      onoff("play_knob", "Playback follows knob"),
      onoff("screen_share", "Screen sharing"),
    ],
  },
  { title: "Power", settings: [onoff("charge_usb", "Charge from computer"), list("low_bat", "Low battery warning", ["Off", "5%", "10%", "20%"])] },
  { title: "Info", page: "info", settings: [] },
  { title: "Reset all settings", page: "reset", settings: [] },
];

/** The pedal's buttons (Settings > Buttons, v56): bit i of an action's mask (buttons.h BB_*). */
export const PEDAL_BUTTONS = ["Home", "Sys", "Save", "G-EQ", "Gate", "OD/FX", "Amp", "Cab", "EQ", "Mod", "Delay", "Reverb"] as const;
export interface ButtonAction {
  key: string;
  label: string;
  /** The buttons as the pedal comes (a mask). */
  def: number;
  /** Back and Settings always keep buttons. */
  required?: boolean;
  /** Shown only when the pedal reports it (an action newer builds have). */
  newer?: boolean;
}
const MB = (i: number) => 16 << i;
const BLOCK_KEYS = ["gate", "od", "amp", "cab", "eq", "mod", "delay", "rev"];
/** In the pedal's order (buttons.h BA_*: its rows). */
export const BUTTON_ACTIONS: ButtonAction[] = [
  { key: "btn_back", label: "Back", def: 1, required: true },
  { key: "btn_settings", label: "Settings", def: 2, required: true },
  { key: "btn_save", label: "Save", def: 4 },
  { key: "btn_geq", label: "Global EQ", def: 8 },
  { key: "btn_home", label: "Home page", def: 0 },
  { key: "btn_looper", label: "Looper", def: MB(4) | MB(5) },
  { key: "btn_drums", label: "Drums", def: MB(6) | MB(7) },
  { key: "btn_tuner", label: "Tuner", def: 0 },
  { key: "btn_tap", label: "Tap tempo", def: 0 },
  { key: "btn_prev_pre", label: "Previous preset", def: 0 },
  { key: "btn_next_pre", label: "Next preset", def: 0 },
  { key: "btn_prev_scn", label: "Previous scene", def: 0 },
  { key: "btn_next_scn", label: "Next scene", def: 0 },
  { key: "btn_fs_mode", label: "Footswitch mode", def: 0 },
  { key: "btn_mixer", label: "Mixer", def: 0, newer: true }, // build 92: the Mixer page
  ...BLOCK_KEYS.map((k, i) => ({ key: `btn_${k}`, label: `${BLOCK_NAMES[i]} page`, def: MB(i) })),
  ...BLOCK_KEYS.map((k, i) => ({ key: `btn_on_${k}`, label: `${BLOCK_NAMES[i]} on/off`, def: 0 })),
];
/** "EQ + Mod", "Gate + Amp + Cab", "None" */
export function buttonsText(mask: number): string {
  const on = PEDAL_BUTTONS.filter((_, i) => (mask >> i) & 1);
  return on.length ? on.join(" + ") : "None";
}

/** Theme colour roles (main.c tc_role), with what each colours on the pedal's screen. */
export const THEME_ROLES: { role: string; label: string }[] = [
  { role: "bg", label: "Background" },
  { role: "panel", label: "Panels" },
  { role: "sel", label: "Selection" },
  { role: "accent", label: "Accent" },
  { role: "text", label: "Text" },
  { role: "dim", label: "Dim text" },
  { role: "off", label: "Off" },
  { role: "track", label: "Tracks" },
  ...BLOCKS.map((b) => ({ role: b.id === "drive" ? "od" : b.id, label: b.name })),
];

/** Display-speed settings (v35, USB only: not on the pedal's Settings page). mem.h memory types. (Screen updates and
 * CPU data cache, also display speed, are on its Display page: SETTINGS_GROUPS.) */
export const MEM_TYPES = ["Device (as the boot program leaves it)", "Uncached", "Write-through", "Write-back"];
export const PERF_SETTINGS: FwSetting[] = [
  list("fb_mem", "Framebuffer memory", MEM_TYPES),
  list("dly_mem", "Delay line memory", MEM_TYPES),
  onoff("lcd_dma", "Panel DMA"),
  onoff("lcd_diff", "Send only changed pixels"),
];

/** Every setting's power-on default (main.c initialisers): what the pedal's "Reset all settings" restores. */
const GEQ_FLAT = [20, 0, 100, 0, 250, 1, 0, 800, 0.9, 0, 2500, 1, 0, 3000, 20000, 0];
const TC_DEFAULT = [0x0c0e12, 0x1a1e25, 0x2c323e, 0xffb030, 0xececec, 0x969ca8, 0x505560, 0x14171d, 0, 0, 0, 0, 0, 0, 0, 0];
export const SETTING_DEFAULTS: Record<string, number> = {
  charge_usb: 1, // firmware build 114: On by default
  theme: 0,
  bright: 1,
  name_size: 0,
  tiles: 0,
  fs_bar: 1,
  show_dsp: 1,
  dsp_blocks: 1,
  battery: 0,
  edited_mark: 0,
  msg_time: 1,
  knob_rev: 0,
  accel: 1,
  hold_move: 2,
  list_load: 0,
  module_btn: 0,
  fs_left: 2 + BLOCKS.length, // Tap tempo
  fs_right: FS_PER_PRESET, // build 117 (#57): Per Preset (was Delay on/off)
  midi_tx: 0, // build 104
  pc_off: 0,
  midi_send: 79, // Program change, scenes, blocks, tuner, mapped CCs (not tap tempo, clock)
  midi_ports: 3, // USB and Bluetooth MIDI, no thru
  knob_dbl: 1, // build 111
  fs_mode: 0,
  fs_both_tap: 0,
  fs_both_hold: 1,
  fs_hold_time: 1,
  knob_menu: 0, // v62: the Tiny Stomp's menu
  knob_fs: 0,
  fs_cyc_presets: 1,
  fs_cyc_scenes: 1,
  fs_cyc_stomp: 1,
  loop_via: 0,
  loop_pos: 0,
  loop_after: 0,
  loop_level: 0,
  dr_pat: 1,
  dr_bpm: 100,
  dr_level: -6,
  dr_tap: 1,
  dr_via: 0,
  loop_page: 1,
  cc_into: 0,
  set_order: 0,
  fs_col_pre: 0,
  fs_col_scn: 1,
  fs_col_stomp: 2,
  fs_col_loop: 3,
  fs_col_mode: 0,
  fs_loop_col: 1,
  fs_tun_col: 1,
  fs_bright: 0,
  fs_off_dim: 0,
  ovl_guard: 1,
  ovl_grace: 1,
  exp_en: 0,
  exp_slot: 0,
  exp_lo: 960,
  exp_hi: 3376,
  exp_btn: 0,
  exp_wire: 0,
  exp_btn2: 9,
  // firmware build 124 (#66): the pedals (pedals.h; the full Dual Stomp adds its Built-in Pedal by itself); 125: pe
  ...Object.fromEntries([1, 2, 3, 4, 5, 6, 7, 8].flatMap((i) => [[`pd${i}`, 0], [`pn${i}`, 1], [`pb${i}`, 0], [`pc${i}`, 0], [`pj${i}`, 1], [`pk${i}`, 1], [`pe${i}`, 127 * 128]])),
  wah_fixed: 1,
  tails: 0,
  def_amp_mode: 0,
  def_cab_len: 0,
  nz_level: 0, // build 163 (#98)
  ...Object.fromEntries(BUTTON_ACTIONS.map((a) => [a.key, a.def])),
  loop_keep: 0,
  loop_start: 0,
  loop_stop: 0, // build 140
  loop_sync: 0,
  loop_auto: 0,
  loop_decay: 0,
  loop_undo: 0,
  dr_start: 0,
  dr_page: 1,
  fs_to_scenes: 0,
  list_hold: 0,
  show_scenes: 0,
  home_view: 0,
  tile_names: 0,
  block_dials: 0,
  dial_pos: 0,
  new_ui: 0,
  ui_style: 0,
  scheme: 8,
  ui_font: 0,
  ask_edits: 1,
  turn_load: 0,
  fs_wrap: 1,
  fs_lights: 1,
  boot_preset: 0,
  in_trim: 0,
  ovl_auto: 1,
  ovl_warn: 1,
  ovl_limit: 4,
  ovl_grace_t: 2,
  ovl_delay: 0,
  ovl_warn_t: 1,
  monitor: 1,
  out_stereo: 1,
  rec_src: 0,
  rec_db: 0,
  mix_gtr: 0, // build 92: the Mixer's Guitar, Display > Level meters
  meters: 0,
  play_level: 1,
  play_knob: 1,
  screen_share: 0,
  low_bat: 2,
  tuner_out: 0,
  tuner_ref: 440,
  midi_ch: 0,
  midi_clock: 0,
  dly_keep: 0,
  midi_out: 1,
  ble: 1,
  bt_audio: 1,
  geq: 0,
  ...Object.fromEntries(parametric("geq").map((x, i) => [x.key, GEQ_FLAT[i]])),
  ...Object.fromEntries(THEME_ROLES.map((r, i) => [`tc_${r.role}`, TC_DEFAULT[i]])),
  fb_mem: 3,
  dly_mem: 3,
  lcd_dma: 1,
  lcd_diff: 0,
  lcd_whole: 1,
  dcache: 1,
};

/* ---- values ---- */

const LOG: Fmt[] = ["hz", "q", "lcut", "hcut"];
export const isLog = (x: FwParam) => x.log ?? LOG.includes(x.fmt);

/** The pedal's text for a value (ui.c fmt_value). */
export function formatValue(x: FwParam, v: number, labels?: readonly string[]): string {
  const r = Math.round;
  switch (x.fmt) {
    case "tenth":
      return (r(v * 100) / 10).toFixed(1);
    case "pct":
      return `${r(v * 100)}%`;
    case "db": {
      if (x.offAtLo && v <= x.lo + 1e-3) return "Off";
      // (a finer step: half dBs, as This preset's volume)
      const d = x.step < 1 ? r(v / x.step) * x.step : r(v);
      return `${d > 0 ? "+" : ""}${Number.isInteger(d) ? d : d.toFixed(1)} dB`;
    }
    case "ms":
      return `${r(v)} ms`;
    case "cent":
      return `${r(Math.max(0, v))} cents`;
    case "int":
      return `${r(v)}`;
    case "onoff":
      return v > 0.5 ? "On" : "Off";
    case "q":
      return v < 0.995 ? v.toFixed(2) : v.toFixed(1);
    case "lcut":
      if (v <= x.lo * 1.0001) return "Off";
      return hzText(v);
    case "hcut":
      if (v >= x.hi * 0.9999) return "Off";
      return hzText(v);
    case "hz":
      return hzText(v);
    case "bpm":
      return `${r(v)} BPM`;
    case "list": {
      const l = labels ?? x.labels ?? [];
      return l[r(v) - x.lo] ?? "?";
    }
    case "fx":
      return fxText(x, v);
    case "pan": {
      const t = r(v * 100);
      return t === 0 ? "C" : `${t < 0 ? "L" : "R"} ${Math.abs(t)}`;
    }
  }
}

/** A module knob's value in its unit, with as many decimals as its range needs. */
function fxText(x: FwParam, v: number): string {
  const span = Math.abs(x.hi - x.lo);
  const digits = span <= 2 ? 2 : span <= 20 ? 1 : 0;
  const n = (d: number) => v.toFixed(d).replace(/^-(0\.?0*)$/, "$1");
  const signed = (d: number) => `${v > 0.0005 ? "+" : ""}${n(d)}`;
  switch (x.unit) {
    case "%":
      return `${Math.round(v * 100)}%`;
    case "Hz":
      return hzText(v);
    case "ms":
      return v < 10 ? `${n(1)} ms` : `${Math.round(v)} ms`;
    case "dB":
      return `${signed(span >= 12 ? 0 : 1)} dB`;
    case "cents":
      return `${signed(0)} cents`;
    case "semitones":
      return `${signed(Number.isInteger(x.lo) && Number.isInteger(x.hi) && span >= 2 ? 0 : 1)} st`;
    case "ratio":
      return `${n(v < 10 ? 1 : 0)}:1`;
    default:
      return n(digits);
  }
}

export function hzText(v: number) {
  if (v < 9.95) return `${v.toFixed(1)} Hz`;
  if (v < 999.5) return `${Math.round(v)} Hz`;
  return `${(Math.round(v / 100) / 10).toFixed(1)} kHz`;
}

/** Knob positions: 0..positions(x). */
export function positions(x: FwParam) {
  if (isLog(x)) return x.step;
  return Math.max(1, Math.round((x.hi - x.lo) / x.step));
}

export function toPosition(x: FwParam, v: number) {
  const n = positions(x);
  const f = isLog(x) ? Math.log(Math.max(v, x.lo) / x.lo) / Math.log(x.hi / x.lo) : (v - x.lo) / (x.hi - x.lo);
  return Math.max(0, Math.min(n, Math.round(f * n)));
}

/** A tidy value for a position: on the control's step, or for log controls three significant digits. */
export function fromPosition(x: FwParam, pos: number) {
  const n = positions(x);
  const f = Math.max(0, Math.min(1, pos / n));
  if (!isLog(x)) return tidy(x.lo + Math.round((f * (x.hi - x.lo)) / x.step) * x.step);
  // three significant digits: fine enough that every position has its own value
  const v = x.lo * (x.hi / x.lo) ** f;
  if (v < 1) return Math.round(v * 1000) / 1000;
  if (v < 10) return Math.round(v * 100) / 100;
  if (v < 100) return Math.round(v * 10) / 10;
  if (v < 1000) return Math.round(v);
  return Math.round(v / 10) * 10;
}

/** The value a double-click gives: the centre of a ± range, a cut off, else unchanged. */
export function resetValue(x: FwParam): number | null {
  if (x.def != null) return x.def;
  if (x.fmt === "db" && x.lo < 0 && x.hi > 0) return 0;
  if (x.fmt === "lcut") return x.lo;
  if (x.fmt === "hcut") return x.hi;
  return null;
}

const tidy = (v: number) => Math.round(v * 1e6) / 1e6;

/* ---- numbers as the pedal reads them ---- */

const f32 = Math.fround;

/** main.c parse_float in single precision; `fused`: as compiled with multiply-adds fused (GCC's default on the M7). */
function pedalParse(s: string, fused: boolean): number {
  let v = 0;
  let frac = f32(0.1);
  let dot = false;
  let i = 0;
  const neg = s[0] === "-";
  if (neg) i = 1;
  for (; i < s.length; i++) {
    const c = s.charCodeAt(i);
    if (c >= 48 && c <= 57) {
      const d = c - 48;
      if (dot) {
        v = fused ? f32(v + d * frac) : f32(v + f32(d * frac));
        frac = f32(frac * f32(0.1));
      } else v = fused ? f32(v * 10 + d) : f32(f32(v * 10) + d);
    } else if (c === 46 && !dot) dot = true;
    else break;
  }
  return neg ? -v : v;
}

/**
 * The shortest decimal text the pedal reads as exactly the single-precision value of `v`, so a value sent equals
 * the pedal's own constant (its EQ Preset rows compare exactly, and "0.9" alone reads as 0.90000004, not 0.9f).
 * The pedal sums digit × 0.1ⁿ in single precision, so the text can differ from the value's own decimals.
 * Prefers text that reads the same whether or not the multiply-add is fused, then the fused reading (the v35 build's
 * parse_float uses vfma for both steps), then the nearest.
 */
export function encode(v: number): string {
  if (!Number.isFinite(v)) return "0";
  const target = f32(v);
  if (target === 0) return "0";
  let fused: string | null = null;
  let plain: string | null = null;
  let near: string | null = null;
  let nearErr = Infinity;
  for (let d = 0; d <= 9; d++) {
    const unit = 10 ** -d;
    for (const k of [0, -1, 1, -2, 2, -3, 3, -4, 4, -5, 5]) {
      const x = Number(target.toFixed(d)) + k * unit;
      if ((x < 0) !== (target < 0) && x !== 0) continue;
      const s = trimZeros(x.toFixed(d));
      if (s.length > 16) continue;
      const a = pedalParse(s, true);
      const b = pedalParse(s, false);
      if (a === target && b === target) return s;
      if (a === target) fused ??= s;
      if (b === target) plain ??= s;
      const err = Math.abs(a - target);
      if (err < nearErr) [near, nearErr] = [s, err];
    }
  }
  return fused ?? plain ?? near ?? trimZeros(target.toFixed(6));
}

function trimZeros(s: string) {
  if (!s.includes(".")) return s === "-0" ? "0" : s;
  const t = s.replace(/0+$/, "").replace(/\.$/, "");
  return t === "-0" ? "0" : t;
}
