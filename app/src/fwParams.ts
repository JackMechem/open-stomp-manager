// Custom firmware (private): its blocks, parameters and settings, with the firmware's own names, units,
// ranges and lists. Mirrors soran-firmware-mod (v35): firmware/apps/v7-ui/blocks.h (pages, labels, per-type
// controls, EQ presets) and main.c (keys[] ranges, skeys[], the Settings groups[]). Keep in step with them;
// fw_proto.rs's tests check the keys against main.c's lists.

import type { ModuleKey } from "./types";

/** How the pedal shows a value (ui.h enum ui_fmt). */
export type Fmt = "tenth" | "pct" | "db" | "ms" | "list" | "hz" | "onoff" | "q" | "lcut" | "hcut" | "cent";

export interface FwParam {
  key: string;
  label: string;
  lo: number;
  hi: number;
  fmt: Fmt;
  /** The app's resolution: a value step, or for log controls the number of knob positions. */
  step: number;
  labels?: readonly string[];
}

const p = (key: string, label: string, lo: number, hi: number, fmt: Fmt, step = 1, labels?: readonly string[]): FwParam => ({ key, label, lo, hi, fmt, step, labels });
const tenth = (key: string, label: string) => p(key, label, 0, 1, "tenth", 0.01);
const pct = (key: string, label: string, hi = 1) => p(key, label, 0, hi, "pct", 0.01);
const db = (key: string, label: string, lo: number, hi: number) => p(key, label, lo, hi, "db", 1);
const hz = (key: string, label: string, lo: number, hi: number) => p(key, label, lo, hi, "hz", 200);
const q = (key: string, label: string) => p(key, label, 0.3, 6, "q", 200);
const list = (key: string, label: string, labels: readonly string[]) => p(key, label, 0, labels.length - 1, "list", 1, labels);
const onoff = (key: string, label: string) => p(key, label, 0, 1, "onoff");

/* ---- blocks (blocks.h) ---- */

export type BlockId = "gate" | "drive" | "amp" | "cab" | "eq" | "mod" | "delay" | "rev";

export interface FwBlock {
  id: BlockId;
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
const DELAY: FwParam[][] = [
  [TIME, pct("delay_fb", "Feedback", 0.95), pct("delay_mix", "Mix"), NOTE],
  [TIME, pct("ana_fb", "Feedback", 1.05), pct("ana_mix", "Mix"), pct("ana_tone", "Tone"), NOTE],
  [TIME, pct("tape_fb", "Feedback", 1.05), pct("tape_mix", "Mix"), pct("tape_wow", "Wow/flutter"), pct("tape_age", "Age"), NOTE],
  [TIME, pct("dmod_fb", "Feedback", 0.95), pct("dmod_mix", "Mix"), hz("dmod_rate", "Rate", 0.1, 3), pct("dmod_depth", "Depth"), NOTE],
  [TIME, pct("rdly_fb", "Feedback", 0.95), pct("rdly_mix", "Mix"), NOTE],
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

/** In block-id order (blocks.h `blocks[]`, the module buttons, `chain` names). */
export const BLOCKS: FwBlock[] = [
  { id: "gate", name: "Gate", module: "gate", on: "gate", params: () => [db("gate_thresh", "Threshold", -80, -20)] },
  { id: "drive", name: "OD/FX", module: "odfx", on: "drive_on", type: list("od_type", "Type", OD_TYPES), params: pick(OD) },
  {
    id: "amp",
    name: "Amp",
    module: "amp",
    on: "amp",
    params: () => [db("amp_in", "Input", -24, 24), db("amp_out", "Output", -36, 12)],
  },
  { id: "cab", name: "Cab", module: "cab", on: "cab", params: () => [db("cab_level", "Level", -24, 12)] },
  { id: "eq", name: "EQ", module: "eq", on: "eq", type: list("eq_type", "Type", EQ_TYPES), params: pick(EQ) },
  { id: "mod", name: "Mod", module: "mod", on: "mod", type: list("mod_type", "Type", MOD_TYPES), params: pick(MOD) },
  { id: "delay", name: "Delay", module: "delay", on: "delay", type: list("delay_type", "Type", DELAY_TYPES), params: pick(DELAY) },
  { id: "rev", name: "Reverb", module: "reverb", on: "rev", type: list("rev_type", "Type", REV_TYPES), params: pick(REV) },
];

/**
 * The list parameters that pick a saved slot (0..n-1) or the last USB upload (n): n is the pedal's slot count,
 * the length of its `slots` reply (50 before v38, 100 from v38).
 */
export const SLOT_PICKERS = { amp: "amp_model", cab: "cab_ir" } as const;
export const PRESETS = 100;
export const PRESET_NAME_MAX = 23;

/** Every preset parameter key (main.c keys[], 154), for the consistency test. */
export function allKeys(): string[] {
  const out: string[] = [];
  for (const b of BLOCKS) {
    out.push(b.on);
    if (b.type) out.push(b.type.key);
    const n = b.type ? b.type.hi + 1 : 1;
    for (let t = 0; t < n; t++) for (const x of b.params(t)) if (!out.includes(x.key)) out.push(x.key);
  }
  out.push("amp_model", "cab_ir");
  for (const b of BLOCKS) out.push(`pos_${b.id}`);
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
/** Settings > Footswitches > Left / Right (main.c lab_fs). */
export const FOOTSWITCH_ACTIONS = ["Previous preset", "Next preset", ...BLOCK_NAMES.map((n) => `${n} on/off`), "Tap tempo"];

export interface FwSetting extends FwParam {
  /** The pedal's list of themes (`themes`) instead of fixed labels. */
  themes?: boolean;
}

export interface SettingsGroup {
  title: string;
  /** "geq": the Global EQ page; "info": the Info page; "reset": Reset all settings. */
  page?: "geq" | "info" | "reset";
  settings: FwSetting[];
}

export const SETTINGS_GROUPS: SettingsGroup[] = [
  {
    title: "Display",
    settings: [
      { ...list("theme", "Theme", []), themes: true },
      list("name_size", "Preset name size", ["Auto", "Large", "Medium"]),
      list("tiles", "Chain tiles show", ["Setting", "On / Off", "Name only"]),
      onoff("fs_bar", "Footswitch bar"),
      onoff("show_dsp", "DSP load"),
      list("battery", "Battery", ["Icon and %", "Icon", "%"]),
      list("msg_time", "Message time", ["1 s", "1.5 s", "3 s", "5 s"]),
    ],
  },
  {
    title: "Controls",
    settings: [
      list("knob_rev", "Knob direction", ["Normal", "Reversed"]),
      list("accel", "Fast turning", ["Off", "Normal", "High"]),
      list("hold_move", "Hold to move a block", ["Off", "0.3 s", "0.5 s", "0.8 s", "1.2 s"]),
      list("list_load", "Preset list loads", ["On press", "As you turn"]),
      list("module_btn", "Module buttons", ["Open the page", "Switch on/off"]),
    ],
  },
  {
    title: "Footswitches",
    settings: [
      list("fs_left", "Left", FOOTSWITCH_ACTIONS),
      list("fs_right", "Right", FOOTSWITCH_ACTIONS),
      onoff("fs_wrap", "Wrap around"),
      onoff("fs_lights", "Lights"),
      list("boot_preset", "At power-on", ["Last used", "First saved", "None"]),
    ],
  },
  {
    title: "Audio",
    settings: [db("in_trim", "Input trim", -12, 12), onoff("ovl_auto", "Overload protection"), onoff("monitor", "Pedal sound to outputs")],
  },
  { title: "Global EQ", page: "geq", settings: [onoff("geq", "Global EQ"), ...parametric("geq")] },
  {
    title: "USB",
    settings: [
      list("rec_src", "Record", ["Processed", "Dry (DI)", "Both (L/R)"]),
      db("rec_db", "Record level", -12, 12),
      p("play_level", "Playback level", 0, 1, "pct", 0.05),
      onoff("play_knob", "Playback follows knob"),
    ],
  },
  { title: "Power", settings: [onoff("charge_usb", "Charge from computer"), list("low_bat", "Low battery warning", ["Off", "5%", "10%", "20%"])] },
  { title: "Info", page: "info", settings: [] },
  { title: "Reset all settings", page: "reset", settings: [] },
];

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

/** Display-speed settings (v35, USB only: not on the pedal's Settings page). mem.h memory types. */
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
  charge_usb: 0,
  theme: 0,
  name_size: 0,
  tiles: 0,
  fs_bar: 1,
  show_dsp: 1,
  battery: 0,
  msg_time: 1,
  knob_rev: 0,
  accel: 1,
  hold_move: 2,
  list_load: 0,
  module_btn: 0,
  fs_left: 0,
  fs_right: 1,
  fs_wrap: 1,
  fs_lights: 1,
  boot_preset: 0,
  in_trim: 0,
  ovl_auto: 1,
  monitor: 1,
  rec_src: 0,
  rec_db: 0,
  play_level: 1,
  play_knob: 1,
  low_bat: 2,
  geq: 0,
  ...Object.fromEntries(parametric("geq").map((x, i) => [x.key, GEQ_FLAT[i]])),
  ...Object.fromEntries(THEME_ROLES.map((r, i) => [`tc_${r.role}`, TC_DEFAULT[i]])),
  fb_mem: 3,
  dly_mem: 3,
  lcd_dma: 1,
  lcd_diff: 1,
};

/* ---- values ---- */

const LOG: Fmt[] = ["hz", "q", "lcut", "hcut"];
export const isLog = (x: FwParam) => LOG.includes(x.fmt);

/** The pedal's text for a value (ui.c fmt_value). */
export function formatValue(x: FwParam, v: number, labels?: readonly string[]): string {
  const r = Math.round;
  switch (x.fmt) {
    case "tenth":
      return (r(v * 100) / 10).toFixed(1);
    case "pct":
      return `${r(v * 100)}%`;
    case "db": {
      const d = r(v);
      return `${d > 0 ? "+" : ""}${d} dB`;
    }
    case "ms":
      return `${r(v)} ms`;
    case "cent":
      return `${r(Math.max(0, v))} cents`;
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
    case "list": {
      const l = labels ?? x.labels ?? [];
      return l[r(v)] ?? "?";
    }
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
