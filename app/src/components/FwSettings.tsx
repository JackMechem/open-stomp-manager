// Custom firmware: the pedal's own settings (Settings on its screen), grouped as it groups them, with
// the Global EQ (curve and presets), the custom theme's colours and Reset all settings. They apply at once and
// the pedal writes them to flash a second after the last change.

import { ArrowCounterClockwiseIcon, ArrowsClockwiseIcon, BatteryHighIcon, BluetoothIcon, CassetteTapeIcon, CopyIcon, EqualizerIcon, FlowArrowIcon, FootprintsIcon, GaugeIcon, GearIcon, HardDriveIcon, InfoIcon, LightbulbIcon, ListIcon, MonitorIcon, PaletteIcon, PianoKeysIcon, PlusIcon, RadioButtonIcon, SkullIcon, SlidersHorizontalIcon, SneakerMoveIcon, SpeakerHifiIcon, SpeakerHighIcon, TrashIcon, UsbIcon } from "@phosphor-icons/react";
import { Fragment, useCallback, useEffect, useRef, useState, type ComponentType } from "react";
import { fwJob, fwSet, setFwUi, useFw, useFwField, useFwStatus, useFwUi, type CcEntry, type FsMapEntry } from "../fw";
import {
  BLOCKS,
  FS_PER_PRESET,
  fsMapTargets,
  type FsTarget,
  BUTTON_ACTIONS,
  buttonsText,
  GEQ_PRESETS,
  groupShown,
  INSTANCES,
  instBlock,
  PEDAL_BUTTONS,
  SETTING_DEFAULTS,
  SETTINGS_GROUPS,
  THEME_ROLES,
  type ButtonAction,
  type FwSetting,
  MAP_OWN,
  PEDAL_ACTIONS,
} from "../fwParams";
import { kindNumber, knobKey } from "../fwModules";
import { FwSettingRow } from "./FwControls";
import SideContent, { useOnPage } from "./SideContent";
import { buildOf } from "../fwData";
import FwEq from "./FwEq";
import { EqPresetPicker } from "./FwSound";
import { InfoRows } from "./FwStatusPage";
import FwDoom, { DOOM_BUILD } from "./FwDoom";
import DrumIcon from "./DrumIcon";
import MixerIcon from "./MixerIcon";
import FwStorage from "./FwStorage";
import { activeShell, ORIGINAL } from "../fwShells";
import { headingCase } from "../text";
import { useTapTempo } from "./FwDrums";
import "./Settings.css";
import { ask, tell } from "../dialogs";

export function Row({ s: given }: { s: FwSetting }) {
  const settings = useFw((st) => st.settings);
  const s = given.needs && given.fallback && !(given.needs in settings) ? given.fallback : given;
  const unsaved = useFw((st) => st.unsaved);
  const themes = useFw((st) => st.themes);
  const busy = useFw((st) => st.busy != null);
  const shells = useFw((st) => st.shells);
  const has = s.key in settings;
  if (s.newer && !has) return null;
  if (shells && s.newUi) return null;
  const on = (key: string) => (key === "new_ui" && shells ? activeShell(shells) !== ORIGINAL : (settings[key] ?? 0) > 0.5);
  if (s.when && on(s.when[0]) !== (s.when[1] === 1)) return null;
  // build 104: a switch packed in a setting with others (bit s.bit of its value)
  const packed = has ? Math.round(settings[s.key]) : 0;
  const value = !has ? null : s.bit != null ? (packed >> s.bit) & 1 : settings[s.key];
  return (
    <FwSettingRow
      param={s}
      value={value}
      labels={s.themes ? themes : undefined}
      unsaved={unsaved.includes(s.key)}
      disabled={busy || !has}
      onChange={(v) => fwSet(s.key, s.bit == null ? v : v > 0.5 ? packed | (1 << s.bit) : packed & ~(1 << s.bit))}
    />
  );
}
const rowKey = (s: FwSetting) => `${s.key}.${s.bit ?? ""}.${s.when?.[1] ?? ""}`;

function GlobalEq({ settings }: { settings: FwSetting[] }) {
  const values = useFw((s) => s.settings);
  const busy = useFw((s) => s.busy != null);
  const [toggle, ...params] = settings;
  const vals = params.map((p) => (p.key in values ? values[p.key] : null));
  return (
    <>
      <Row s={toggle} />
      <div className="fw-geq-head">
        <span className="setting-label">Curve</span>
        <EqPresetPicker type={0} params={params} values={vals} disabled={busy} list={GEQ_PRESETS} />
      </div>
      <FwEq type={0} params={params} values={vals} editable={!busy} onSet={(k, v) => fwSet(k, v)} />
      {params.map((p) => (
        <Row key={p.key} s={p} />
      ))}
    </>
  );
}

/** The custom theme's colours. Changing one switches the pedal to Custom, starting from the theme in use. */
function ThemeColours() {
  const tc = useFw((s) => s.themeColors);
  const busy = useFw((s) => s.busy != null);
  const colours = new Map(tc?.colors ?? []);
  // a colour input fires on every movement: send the last one a moment after it settles
  const timers = useRef(new Map<string, ReturnType<typeof setTimeout>>());
  const [local, setLocal] = useState<Record<string, string>>({});
  useEffect(() => setLocal({}), [tc]);
  const send = (role: string, hex: string) => {
    setLocal((l) => ({ ...l, [role]: hex }));
    clearTimeout(timers.current.get(role));
    timers.current.set(
      role,
      setTimeout(() => fwJob({ type: "themeColor", role, color: hex.replace("#", "").toUpperCase() }), 150),
    );
  };
  return (
    <section className="settings-group">
      <div className="settings-group-head">
        <h3>Theme Colours</h3>
        <p>
          The pedal's screen colours ({tc ? `now: ${tc.name}` : "reading…"}). Changing one makes a Custom theme from the one in use. A block left on
          “Default” keeps its usual colour.
        </p>
      </div>
      <div className="fw-colours">
        {THEME_ROLES.map(({ role, label }, i) => {
          const c = local[role] ?? (colours.get(role) ? `#${colours.get(role)}` : null);
          const block = i >= 8;
          return (
            <label key={role} className="fw-colour">
              <input type="color" value={c ?? "#000000"} disabled={busy || !tc} onChange={(e) => send(role, e.target.value)} />
              <span className="fw-colour-label">{label}</span>
              <span className="fw-colour-value">{c ? c.toUpperCase() : block ? "Default" : "—"}</span>
              {block && c && (
                <button
                  className="button button-small button-quiet"
                  title="Back to the block's usual colour"
                  disabled={busy}
                  onClick={(e) => {
                    e.preventDefault();
                    fwJob({ type: "themeColor", role, color: "000000" });
                  }}
                >
                  Default
                </button>
              )}
            </label>
          );
        })}
      </div>
      <div className="settings-buttons">
        <button className="button button-small" disabled={busy || !tc} title="Make the theme in use the Custom theme, to edit it" onClick={() => fwJob({ type: "themeCopy" })}>
          <CopyIcon size={14} /> Copy the Theme in Use to Custom
        </button>
      </div>
    </section>
  );
}

/** Readable names for the CC targets: "Delay: Mix", "Global EQ: Bass", ...; the key for anything else. */
export function targetLabels(): Map<string, string> {
  const m = new Map<string, string>([
    ["volume", "Volume (with the master knob)"],
    ["drums", "Drums: start / stop"],
    ["looper", "Looper mode (footswitches)"],
    ["volume_pedal", "Volume pedal (heel silent, toe full)"],   // firmware build 124
  ]);
  for (const b of BLOCKS) {
    m.set(b.on, `${b.name}: On / Off`);
    if (b.type) m.set(b.type.key, `${b.name}: Type`);
    const types = b.type?.labels ?? [""];
    types.forEach((t, i) => {
      for (const p of b.params(i)) if (!m.has(p.key)) m.set(p.key, `${b.name}${types.length > 1 ? ` ${t}` : ""}: ${p.label}`);
    });
  }
  // v58: a copy's control k<n> is whichever its type has there ("Delay 2: Tone / Wow/flutter / Rate"); v60e: the
  // Wah's own keys ("Wah: Model", "Wah: Position")
  for (const id of INSTANCES.slice(BLOCKS.length)) {
    const b = instBlock(id);
    m.set(b.on, `${b.name}: On / Off`);
    if (b.type) m.set(b.type.key, `${b.name}: ${b.type.label}`);
    const at = new Map<string, string[]>();
    (b.type?.labels ?? [""]).forEach((_, i) => {
      for (const p of b.params(i)) if (!at.get(p.key)?.includes(p.label)) at.set(p.key, [...(at.get(p.key) ?? []), p.label]);
    });
    for (const [k, l] of at) m.set(k, `${b.name}: ${l.join(" / ")}`);
  }
  // build 77: an installed effect module's knobs (od_m0..7, ...; a copy's k0..7): which knob depends on the module
  for (const id of INSTANCES) {
    const b = instBlock(id);
    if (kindNumber(b.kind) == null) continue;
    for (let j = 0; j < 8; j++) if (!m.has(knobKey(id, j))) m.set(knobKey(id, j), `${b.name}: Module knob ${j + 1}`);
  }
  m.set("chain_free", "Chain: Free (on) / Fixed");
  m.set("p_vol", "Mixer: This preset"); // build 92
  for (const g of SETTINGS_GROUPS) for (const x of g.settings) if (!m.has(x.key)) m.set(x.key, `${g.title}: ${x.label}`);
  return m;
}

// (build 120: an entry's channel goes too, when the pedal lists channels; older builds take no channel)
const ccLine = (e: CcEntry, verb: "set" | "del") =>
  verb === "set"
    ? `set ${e.preset ? "p" : "g"} ${e.cc} ${e.target ?? "none"} ${e.lo} ${e.hi}${e.ch != null ? ` ${e.ch}` : ""}`
    : `del ${e.preset ? "p" : "g"} ${e.cc} ${e.target ?? "none"}`;
const CHANNELS = ["Receive", ...Array.from({ length: 16 }, (_, i) => `Ch. ${i + 1}`)];
/** Build 120: an entry's channel (0: the receive channel). */
function ChannelPick({ ch, busy, onChange }: { ch: number; busy: boolean; onChange: (ch: number) => void }) {
  return (
    <select className="select" value={ch} aria-label="MIDI channel" disabled={busy} title="The MIDI channel this mapping listens on" onChange={(x) => onChange(Number(x.target.value))}>
      {CHANNELS.map((c, i) => (
        <option key={i} value={i}>{c}</option>
      ))}
    </select>
  );
}

/** Firmware build 122 (#64): this preset's Follow Global (the pedal's Preset page > Mappings): on, only the global maps
 * play; off, the preset's entries take over for their CC or expression slot. null: older firmware (its entries always
 * did), or no preset loaded. */
function useFollowGlobal(): boolean | null {
  const status = useFwStatus();
  if (status[MAP_OWN] == null || !(Number(status.preset ?? 0) > 0)) return null;
  return Number(status[MAP_OWN]) < 0.5;
}

const FOLLOW_GLOBAL: FwSetting = { key: MAP_OWN, label: "This preset: Follow Global", lo: 0, hi: 1, fmt: "onoff", step: 1 };

/** The switch for it, on the MIDI CC and expression pages (the pedal has it on the Preset page). */
function FollowGlobal() {
  const follow = useFollowGlobal();
  const busy = useFw((s) => s.busy != null);
  if (follow == null) return null;
  return (
    <FwSettingRow param={FOLLOW_GLOBAL} value={follow ? 1 : 0} disabled={busy} onChange={(v) => fwSet(MAP_OWN, v > 0.5 ? 0 : 1)} />
  );
}

/** One entry of the maps, edited in place (a change = remove the old entry, add the new). */
/** v60: the full Dual Stomp's expression pedal: its slots A / B are CCs 128 / 129 in the maps. */
const EXP_CC = 128;
/** An id's short name: v60 slots A / B; build 124: a pedal's state, or a footswitch's toggle controls (ids 160 ..). */
const expName = (cc: number, pedals = false) =>
  cc >= EXP_CC + 32 ? `P${((cc - EXP_CC - 32) >> 1) + 1} Fs ${((cc - EXP_CC - 32) & 1) + 1}`
  : pedals || cc > EXP_CC + 1 ? `P${((cc - EXP_CC) >> 2) + 1} S${((cc - EXP_CC) & 3) + 1}`
  : cc === EXP_CC ? "Exp A" : "Exp B";

function CcRow({ e, labels, targets, hasPreset, busy, chans = false, noId = false }: { e: CcEntry; labels: Map<string, string>; targets: string[]; hasPreset: boolean; busy: boolean; chans?: boolean; noId?: boolean }) {
  const change = (n: CcEntry) => {
    fwJob({ type: "cc", line: ccLine(e, "del") });
    fwJob({ type: "cc", line: ccLine(n, "set") });
  };
  const pct = (v: string) => Math.max(0, Math.min(100, Math.round(Number(v) || 0)));
  const pedals = useFw((s) => "pd1" in s.settings);
  const id = e.cc >= EXP_CC ? expName(e.cc, pedals) : `CC ${e.cc}`;
  const [lo, hi] = e.cc >= EXP_CC + 32 ? ["Off", "On"] : e.cc >= EXP_CC ? ["At heel", "At toe"] : ["At 0", "At 127"];
  // (rows of the same fields: a screen reader hears which one it is in)
  const of = `${id}, ${e.target ? labels.get(e.target) ?? e.target : "nothing"}`;
  return (
    <div className={chans ? "fw-cc-row fw-cc-ch" : "fw-cc-row"}>
      {noId ? (
        <span />
      ) : e.cc >= EXP_CC ? (
        <span className="fw-cc-num" title={pedals ? "A pedal (P) and its state (S) or footswitch (Fs), as Settings › Expression pedal lists them" : "The expression pedal: its slot A or B"}>
          {expName(e.cc, pedals)}
        </span>
      ) : (
        <input className="fw-cc-num" aria-label={`CC number for ${of}`} type="number" min={0} max={127} value={e.cc} disabled={busy}
          onChange={(x) => change({ ...e, cc: Math.max(0, Math.min(127, Math.round(Number(x.target.value) || 0))) })} />
      )}
      <select className="select" aria-label={`Control for ${id}`} value={e.target ?? ""} disabled={busy} onChange={(x) => change({ ...e, target: x.target.value || null })}>
        {e.preset && <option value="">Nothing (silences the global map's)</option>}
        {targets.map((t) => (
          <option key={t} value={t}>{labels.get(t) ?? t}</option>
        ))}
      </select>
      <input className="fw-cc-num" type="number" min={0} max={100} aria-label={`${lo}, percent, ${of}`} value={e.lo} disabled={busy || !e.target}
        title={e.cc >= EXP_CC + 32 ? "The value with the footswitch off, in % of the control's range" : e.cc >= EXP_CC ? "The value with the pedal at the heel, in % of the control's range" : "The value at CC 0, in % of the control's range"}
        onChange={(x) => change({ ...e, lo: pct(x.target.value) })} />
      <input className="fw-cc-num" type="number" min={0} max={100} aria-label={`${hi}, percent, ${of}`} value={e.hi} disabled={busy || !e.target}
        title={e.cc >= EXP_CC + 32 ? "The value with the footswitch on, in % of the control's range" : e.cc >= EXP_CC ? "The value with the pedal at the toe, in % of the control's range" : "The value at CC 127, in % of the control's range"}
        onChange={(x) => change({ ...e, hi: pct(x.target.value) })} />
      {chans && (e.ch != null && e.cc < EXP_CC ? <ChannelPick ch={e.ch} busy={busy} onChange={(ch) => change({ ...e, ch })} /> : <span />)}
      <select className="select fw-cc-where" aria-label={`Where ${of} applies`} value={e.preset ? "p" : "g"} disabled={busy || (!e.preset && !hasPreset) || (!e.target && e.preset)}
        onChange={(x) => change({ ...e, preset: x.target.value === "p" })}>
        <option value="g">Global</option>
        <option value="p">This preset</option>
      </select>
      <button className="button button-small" disabled={busy} title="Remove" aria-label={`Remove ${of}`} onClick={() => fwJob({ type: "cc", line: ccLine(e, "del") })}>
        <TrashIcon size={14} />
      </button>
    </div>
  );
}

/** Settings > Expression pedal (firmware build 89, issue #14): each slot's mapping (CC 128 / 129 in the maps), what it
 * drives, mapped on the pedal (learn a|b), edited here (control, heel, toe, where), cleared. */
function ExpSlot({ slot, labels, targets }: { slot: 0 | 1; labels: Map<string, string>; targets: string[] }) {
  const map = useFw((s) => s.ccMap);
  const busy = useFw((s) => s.busy != null);
  const status = useFwStatus();
  const hasPreset = Number(status.preset ?? 0) > 0;
  const cc = EXP_CC + slot;
  const name = slot ? "B" : "A";
  const own = map.filter((e) => e.cc === cc);
  // the map in use: the preset's entries for the slot replace the global map's (build 122: unless it follows the global)
  const follow = useFollowGlobal();
  const live = follow !== true && own.some((e) => e.preset) ? own.filter((e) => e.preset) : own.filter((e) => !e.preset);
  const learning = status.exp_learn === String(slot + 1);
  const canLearn = status.exp_learn != null;
  const [add, setAdd] = useState<CcEntry>({ preset: false, cc, target: null, lo: 0, hi: 100, ch: null });
  const drives = live.length
    ? live.map((e) => (e.target ? labels.get(e.target) ?? e.target : "Nothing (this preset)")).join(", ")
    : slot ? "The Wah (its Position)" : "Volume";
  return (
    <div className="fw-exp-slot">
      <div className="setting">
        <div className="setting-text">
          <span className="setting-label">Slot {name}</span>
          <span className="setting-description">
            {learning ? "On the pedal: select a control, then move the pedal." : drives}
          </span>
        </div>
        <div className="fw-exp-actions">
          {canLearn && (
            <button className="button button-small" disabled={busy}
              title="Map it on the pedal: select a control on its screen, then move the pedal"
              onClick={() => fwJob({ type: "cc", line: learning ? "learn exp_off" : `learn ${name.toLowerCase()}` })}>
              {learning ? "Stop" : "Map on the Pedal"}
            </button>
          )}
          <button className="button button-small" disabled={busy || own.length === 0}
            onClick={() => {
              fwJob({ type: "cc", line: `del g ${cc}` });
              if (own.some((e) => e.preset)) fwJob({ type: "cc", line: `del p ${cc}` });
            }}>
            Clear
          </button>
        </div>
      </div>
      {own.length > 0 && (
        <div className="fw-cc-row fw-cc-head">
          <span /><span>Control</span><span>At heel</span><span>At toe</span><span>Where</span><span />
        </div>
      )}
      {own.map((e, i) => (
        <CcRow key={`${e.preset}-${e.target}-${i}`} e={e} labels={labels} targets={targets} hasPreset={hasPreset} busy={busy} />
      ))}
      <div className="fw-cc-row">
        <span className="fw-cc-num">{expName(cc)}</span>
        <select className="select" aria-label={`New assignment for slot ${name}: control`} value={add.target ?? ""} disabled={busy} onChange={(x) => setAdd({ ...add, target: x.target.value || null })}>
          <option value="">Choose a control…</option>
          {targets.map((t) => (
            <option key={t} value={t}>{labels.get(t) ?? t}</option>
          ))}
        </select>
        <input className="fw-cc-num" type="number" min={0} max={100} aria-label={`New assignment for slot ${name}: at heel, percent`} value={add.lo} disabled={busy} title="At the heel, in % of the control's range"
          onChange={(x) => setAdd({ ...add, lo: Math.max(0, Math.min(100, Math.round(Number(x.target.value) || 0))) })} />
        <input className="fw-cc-num" type="number" min={0} max={100} aria-label={`New assignment for slot ${name}: at toe, percent`} value={add.hi} disabled={busy} title="At the toe, in % of the control's range"
          onChange={(x) => setAdd({ ...add, hi: Math.max(0, Math.min(100, Math.round(Number(x.target.value) || 0))) })} />
        <select className="select fw-cc-where" aria-label={`New assignment for slot ${name}: where`} value={add.preset ? "p" : "g"} disabled={busy || !hasPreset} onChange={(x) => setAdd({ ...add, preset: x.target.value === "p" })}>
          <option value="g">Global</option>
          <option value="p">This preset</option>
        </select>
        <button className="button button-small" disabled={busy || !add.target} title="Add" aria-label={`Add to slot ${name}`} onClick={() => fwJob({ type: "cc", line: ccLine(add, "set") })}>
          <PlusIcon size={14} />
        </button>
      </div>
    </div>
  );
}

/** Firmware build 124 (#66): the pedals, as Settings > Expression Pedal lists them (pedals.h). Settings pd1..8: 0 none,
 * 1 the pedal's own (the full Dual Stomp's built-in pedal, the Tiny Stomp's Exp / Ctrl jack), 2 a footswitch, 3 + ch *
 * 128 + cc a MIDI pedal; pn its states (1..4); pb / pc its footswitches (0 none, 1 the built-in button or the jack's
 * tip, 2 the jack's ring, 3 + kind * 4096 + ch * 128 + number a MIDI one: kind 0 CC, 1 note, 2 program change); pj /
 * pk what they do (PEDAL_ACTIONS); build 125: pe a MIDI pedal's ends (heel + 128 * toe). In the CC maps a pedal's
 * state s is id 128 + 4 d + s, a footswitch's toggle controls 160 + 2 d + b. Status `pd=<state>:<pos %>:<reading>,...`
 * (- none; the reading since build 125), `exp=` field 11: 1 Add a Pedal listening, 2 a footswitch. */
const PD_N = 8;
const PE_DEF = 127 * 128;
const pdState = (d: number, s: number) => EXP_CC + 4 * d + s;
const pdToggle = (d: number, b: number) => EXP_CC + 4 * PD_N + 2 * d + b;
interface Pedal {
  d: number;
  /** 0 none, 1 the pedal's own, 2 a footswitch, 3 MIDI */
  kind: number;
  src: number;
  states: number;
  codes: [number, number];
  acts: [number, number];
}
const moves = (p: Pedal) => p.kind === 1 || p.kind === 3;
const jackFs = (p: Pedal) => p.kind === 2 && p.codes.some((c) => c === 1 || c === 2);
function readPedals(values: Record<string, number>): Pedal[] {
  return Array.from({ length: PD_N }, (_, d) => {
    const k = (key: string, def: number) => Math.round(values[`${key}${d + 1}`] ?? def);
    const src = k("pd", 0);
    const kind = src >= 3 ? 3 : src < 0 ? 0 : src;
    const p: Pedal = { d, kind, src, states: 1, codes: [k("pb", 0), k("pc", 0)], acts: [k("pj", 1), k("pk", 1)] };
    p.states = moves(p) ? Math.max(1, Math.min(4, k("pn", 1))) : 1;
    return p;
  });
}
/** As pedals.h pd_name: "Built-in Pedal", "Exp / Ctrl Pedal", "Exp / Ctrl Footswitch", "MIDI Pedal 2", "MIDI Footswitch 1". */
function pedalName(p: Pedal, all: Pedal[], tiny: boolean): string {
  if (p.kind === 1) return tiny ? "Exp / Ctrl Pedal" : "Built-in Pedal";
  if (jackFs(p)) return "Exp / Ctrl Footswitch";
  if (p.kind === 0) return `Pedal ${p.d + 1}`;
  const n = 1 + all.filter((e) => e.d < p.d && e.kind === p.kind && !jackFs(e)).length;
  return `${p.kind === 2 ? "MIDI Footswitch" : "MIDI Pedal"} ${n}`;
}
/** A footswitch's code, as pedals.h pd_code_text: "CC 80, Ch 1", "Tip switch", "Built-in button". */
function footswitchText(c: number, tiny: boolean): string {
  if (c === 1) return tiny ? "Tip switch" : "Built-in button";
  if (c === 2) return "Ring switch";
  const x = c - 3;
  return `${["CC", "Note", "PC"][x >> 12] ?? "CC"} ${x & 127}, Ch ${(x >> 7) & 31}`;
}
/** The status line's `pd=`: each pedal's state, position (0..1) and reading (null: none). */
function usePedalStatus(): { st: number; pos: number | null; raw: number | null }[] {
  const pd = useFwField((f) => f.pd ?? "");
  return pd.split(",").map((e) => {
    const [st, pos, raw] = e.split(":");
    const n = (t?: string) => (t == null || t === "-" || t === "" ? null : Number(t));
    return { st: Number(st) || 0, pos: n(pos) == null ? null : n(pos)! / 100, raw: n(raw) };
  });
}
const pct = (v: string) => Math.max(0, Math.min(100, Math.round(Number(v) || 0)));

/** A pedal state's (or a toggle footswitch's) controls: the CC maps' entries for id, and adding one. */
function PedalMaps({ id, labels, targets, toggle }: { id: number; labels: Map<string, string>; targets: string[]; toggle: boolean }) {
  const map = useFw((s) => s.ccMap);
  const busy = useFw((s) => s.busy != null);
  const hasPreset = Number(useFwStatus().preset ?? 0) > 0;
  const own = map.filter((e) => e.cc === id);
  const [add, setAdd] = useState<CcEntry>({ preset: false, cc: id, target: null, lo: 0, hi: 100, ch: null });
  const [lo, hi] = toggle ? ["Off", "On"] : ["At heel", "At toe"];
  return (
    <>
      {own.length > 0 && (
        <div className="fw-cc-row fw-cc-head">
          <span /><span>Control</span><span>{lo}</span><span>{hi}</span><span>Where</span><span />
        </div>
      )}
      {own.map((e, i) => (
        <CcRow key={`${e.preset}-${e.target}-${i}`} e={e} labels={labels} targets={targets} hasPreset={hasPreset} busy={busy} noId />
      ))}
      <div className="fw-cc-row">
        <span />
        <select className="select" aria-label={`New assignment for ${expName(id, true)}: control`} value={add.target ?? ""} disabled={busy} onChange={(x) => setAdd({ ...add, target: x.target.value || null })}>
          <option value="">Add a control…</option>
          {targets.map((t) => (
            <option key={t} value={t}>{labels.get(t) ?? t}</option>
          ))}
        </select>
        <input className="fw-cc-num" type="number" min={0} max={100} aria-label={`New assignment for ${expName(id, true)}: ${lo}, percent`} value={add.lo} disabled={busy} title={`${lo}, in % of the control's range`}
          onChange={(x) => setAdd({ ...add, lo: pct(x.target.value) })} />
        <input className="fw-cc-num" type="number" min={0} max={100} aria-label={`New assignment for ${expName(id, true)}: ${hi}, percent`} value={add.hi} disabled={busy} title={`${hi}, in % of the control's range`}
          onChange={(x) => setAdd({ ...add, hi: pct(x.target.value) })} />
        <select className="select fw-cc-where" aria-label={`New assignment for ${expName(id, true)}: where`} value={add.preset ? "p" : "g"} disabled={busy || !hasPreset} onChange={(x) => setAdd({ ...add, preset: x.target.value === "p" })}>
          <option value="g">Global</option>
          <option value="p">This preset</option>
        </select>
        <button className="button button-small" disabled={busy || !add.target} title="Add" aria-label={`Add to ${expName(id, true)}`} onClick={() => fwJob({ type: "cc", line: ccLine(add, "set") })}>
          <PlusIcon size={14} />
        </button>
      </div>
    </>
  );
}

/** Calibrate (build 125): rock the pedal; Done keeps the lowest and highest readings as its ends (the built-in or jack
 * pedal's exp_lo / exp_hi, a MIDI pedal's pe), as the pedal's own Calibrate page does. */
function PedalCalibrate({ p, onClose }: { p: Pedal; onClose: () => void }) {
  const live = usePedalStatus()[p.d];
  const values = useFw((s) => s.settings);
  const model = useFwField((f) => Number(f.model) || 0);
  const wiring = useFwField((f) => Number(f.exp?.split(",")[8] ?? 0));
  const [range, setRange] = useState<[number, number] | null>(null);
  const [why, setWhy] = useState("");
  const raw = live?.raw ?? null;
  useEffect(() => {
    if (raw == null) return;
    setRange((r) => (r ? [Math.min(r[0], raw), Math.max(r[1], raw)] : [raw, raw]));
  }, [raw]);
  const min = p.kind === 3 ? 8 : model === 3 ? 200 : 400;
  const done = () => {
    if (!range || range[1] - range[0] < min) {
      setWhy("Too little travel: rock it fully back and fully forward.");
      return;
    }
    if (p.kind === 3) fwSet(`pe${p.d + 1}`, range[0] + 128 * range[1]);
    else {
      const rev = model !== 3 && (values.exp_lo ?? 0) > (values.exp_hi ?? 0);   // (the built-in pedal turned round: kept so)
      fwSet("exp_lo", rev ? range[1] : range[0]);
      fwSet("exp_hi", rev ? range[0] : range[1]);
      if (model === 3 && wiring) fwSet("exp_cal", wiring);
    }
    onClose();
  };
  if (live && live.raw === undefined) return <p className="fw-note">Calibrating from here needs firmware build 125: use Calibrate on the pedal.</p>;
  return (
    <div className="fw-pedal-step">
      <h4 className="fw-pp-title">Calibrate</h4>
      <p className="setting-description">
        Rock the pedal fully back and fully forward, holding it a moment at each end, then press Done.
      </p>
      <div className="fw-pedal-live">
        <span>Position: {raw == null ? (p.kind === 3 ? "Move it" : "Not in use") : `${Math.round((live?.pos ?? 0) * 100)} % (${raw})`}</span>
        <span>Range: {range ? `${range[0]} - ${range[1]}` : "Rock it"}</span>
      </div>
      {why && <p className="setting-description">{why}</p>}
      <div className="fw-exp-actions">
        <button className="button button-small" onClick={done}>Done</button>
        <button className="button button-small" onClick={onClose}>Cancel</button>
      </div>
    </div>
  );
}

/** Add a Pedal's last step: its footswitch, if it has one (USB cc learn button <n>). */
function PedalFootswitchStep({ p, onClose }: { p: Pedal; onClose: () => void }) {
  const learning = useFwField((f) => f.exp?.split(",")[11] ?? "0") === "2";
  const had = useRef(p.codes.filter(Boolean).length);
  const now = p.codes.filter(Boolean).length;
  useEffect(() => {
    if (now > had.current) onClose();
  }, [now, onClose]);
  return (
    <div className="fw-pedal-step">
      <h4 className="fw-pp-title">Footswitch</h4>
      <p className="setting-description">
        {learning ? "Press the footswitch now." : "Does the pedal have a footswitch (a toe switch, or one on its own cable)? Add it, then press it."}
      </p>
      <div className="fw-exp-actions">
        <button className="button button-small" onClick={() => fwJob({ type: "cc", line: learning ? "learn pedal_off" : `learn button ${p.d + 1}` })}>
          {learning ? "Stop" : "Add Its Footswitch"}
        </button>
        <button className="button button-small" onClick={() => { if (learning) fwJob({ type: "cc", line: "learn pedal_off" }); onClose(); }}>
          No Footswitch
        </button>
      </div>
    </div>
  );
}

function PedalCard({ p, all, settings, labels, targets, step, onCalibrate, onClose }: {
  p: Pedal; all: Pedal[]; settings: FwSetting[]; labels: Map<string, string>; targets: string[];
  step: "cal" | "fs" | null; onCalibrate: () => void; onClose: () => void;
}) {
  const values = useFw((s) => s.settings);
  const busy = useFw((s) => s.busy != null);
  const model = useFwField((f) => Number(f.model) || 0);
  const live = usePedalStatus()[p.d];
  const learning = useFwField((f) => f.exp?.split(",")[11] ?? "0") === "2";
  const tiny = model === 3;
  const name = pedalName(p, all, tiny);
  const n = p.d + 1;
  const builtin = model === 1 && p.kind === 1;
  const ends = Math.round(values[`pe${n}`] ?? PE_DEF);
  const where = p.kind === 3 ? `CC ${(p.src - 3) & 127}, Ch ${(p.src - 3) >> 7}` : p.kind === 1 ? (tiny ? "The Exp / Ctrl jack" : "On the pedal") : `${p.codes.filter(Boolean).length} footswitch${p.codes.filter(Boolean).length === 1 ? "" : "es"}`;
  const pos = !moves(p) ? "" : live?.pos == null ? (p.kind === 1 ? "Not in use" : "Waiting") : `${p.states > 1 ? `State ${(live.st ?? 0) + 1}, ` : ""}${Math.round(live.pos * 100)} %`;
  const hw = settings.filter((s) => ["exp_en", "exp_wire", "exp_lo", "exp_hi"].includes(s.key) && (s.key !== "exp_wire" || tiny));
  const remove = async () => {
    if (!(await ask({ title: `Remove ${name}?`, text: "Its global controls go too.", yes: "Remove", danger: true }))) return;
    for (let s = 0; s < 4; s++) fwJob({ type: "cc", line: `del g ${pdState(p.d, s)}` });
    for (let b = 0; b < 2; b++) fwJob({ type: "cc", line: `del g ${pdToggle(p.d, b)}` });
    fwSet(`pd${n}`, 0); fwSet(`pn${n}`, 1); fwSet(`pb${n}`, 0); fwSet(`pc${n}`, 0); fwSet(`pj${n}`, 1); fwSet(`pk${n}`, 1); fwSet(`pe${n}`, PE_DEF);
  };
  const removeFs = (b: number) => {
    fwSet(b ? `pc${n}` : `pb${n}`, 0);
    fwSet(b ? `pk${n}` : `pj${n}`, moves(p) ? 0 : 1);
    fwJob({ type: "cc", line: `del g ${pdToggle(p.d, b)}` });
  };
  return (
    <div className="fw-exp-slot">
      <div className="setting">
        <div className="setting-text">
          <span className="setting-label">{name}</span>
          <span className="setting-description">{pos ? `${where} · ${pos}` : where}</span>
        </div>
        <div className="fw-exp-actions">
          {moves(p) && step == null && (
            <button className="button button-small" disabled={busy} onClick={onCalibrate}>Calibrate</button>
          )}
          {!builtin && (
            <button className="button button-small" disabled={busy} onClick={remove}>{moves(p) ? "Remove Pedal" : "Remove Footswitch"}</button>
          )}
        </div>
      </div>
      {step === "cal" && <PedalCalibrate p={p} onClose={onClose} />}
      {step === "fs" && <PedalFootswitchStep p={p} onClose={onClose} />}
      {p.kind === 1 && hw.map((s) => <Row key={rowKey(s)} s={s} />)}
      {p.kind === 3 && ends !== PE_DEF && (
        <div className="setting">
          <div className="setting-text">
            <span className="setting-label">Calibration</span>
            <span className="setting-description">CC {ends & 127} at the heel, CC {ends >> 7} at the toe</span>
          </div>
          <div className="fw-exp-actions">
            <button className="button button-small" disabled={busy} onClick={() => fwSet(`pe${n}`, PE_DEF)}>Reset</button>
          </div>
        </div>
      )}
      {moves(p) && (
        <div className="setting">
          <div className="setting-text">
            <span className="setting-label">States</span>
            <span className="setting-description">Each state moves its own controls; a footswitch on Next State steps through them.</span>
          </div>
          <select className="select" aria-label="States" value={p.states} disabled={busy} onChange={(x) => fwSet(`pn${n}`, Number(x.target.value))}>
            {[1, 2, 3, 4].map((k) => (
              <option key={k} value={k}>{k}</option>
            ))}
          </select>
        </div>
      )}
      {moves(p) &&
        Array.from({ length: p.states }, (_, s) => (
          <Fragment key={`s${s}`}>
            <h4 className="fw-pp-title">{p.states > 1 ? `State ${s + 1}` : "Controls"}</h4>
            <PedalMaps id={pdState(p.d, s)} labels={labels} targets={targets} toggle={false} />
          </Fragment>
        ))}
      {p.codes.map((c, b) =>
        c ? (
          <Fragment key={`b${b}`}>
            <div className="setting">
              <div className="setting-text">
                <span className="setting-label">Footswitch {b + 1}</span>
                <span className="setting-description">{footswitchText(c, tiny)}</span>
              </div>
              <div className="fw-exp-actions">
                <select className="select" aria-label={`Footswitch ${b + 1}`} value={p.acts[b]} disabled={busy} onChange={(x) => fwSet(b ? `pk${n}` : `pj${n}`, Number(x.target.value))}>
                  {PEDAL_ACTIONS.map((a, k) => (
                    <option key={k} value={k}>{a}</option>
                  ))}
                </select>
                <button className="button button-small" disabled={busy} aria-label={`Remove footswitch ${b + 1}`} onClick={() => removeFs(b)}>Remove</button>
              </div>
            </div>
            {p.acts[b] === 1 && <PedalMaps id={pdToggle(p.d, b)} labels={labels} targets={targets} toggle />}
          </Fragment>
        ) : null,
      )}
      {p.codes.some((c) => !c) && step !== "fs" && (
        <div className="setting">
          <div className="setting-text">
            <span className="setting-label">Add a Footswitch</span>
            <span className="setting-description">
              {learning ? "Press the footswitch now." : "The pedal's toe switch, a MIDI one, the jack's: press, then press it."}
            </span>
          </div>
          <div className="fw-exp-actions">
            <button className="button button-small" disabled={busy}
              onClick={() => fwJob({ type: "cc", line: learning ? "learn pedal_off" : `learn button ${n}` })}>
              {learning ? "Stop" : "Listen"}
            </button>
          </div>
        </div>
      )}
    </div>
  );
}

/** Settings > Expression pedal on firmware with pedals (build 124): a card each, Add a Pedal (then, for a pedal,
 * Calibrate and its footswitch, as on the pedal). */
function Pedals({ settings, labels, targets }: { settings: FwSetting[]; labels: Map<string, string>; targets: string[] }) {
  const values = useFw((s) => s.settings);
  const busy = useFw((s) => s.busy != null);
  const model = useFwField((f) => Number(f.model) || 0);
  const learning = useFwField((f) => f.exp?.split(",")[11] ?? "0") === "1";
  const all = readPedals(values);
  const shown = all.filter((p) => p.kind);
  // a pedal's Calibrate, or Add a Pedal's steps for a new pedal (fromAdd: Calibrate, then its footswitch)
  const [setup, setSetup] = useState<{ d: number; step: "cal" | "fs"; fromAdd: boolean } | null>(null);
  const close = useCallback(
    (d: number) => setSetup((u) => (u && u.d === d && u.fromAdd && u.step === "cal" ? { ...u, step: "fs" } : null)),
    [],
  );
  const armed = useRef<number[] | null>(null);   // the pedals there when Add a Pedal started listening
  const srcs = all.map((p) => p.src).join(",");
  useEffect(() => {
    if (!armed.current) return;
    const was = armed.current;
    const fresh = all.find((p) => p.kind && !was[p.d]);
    if (!fresh) return;
    armed.current = null;
    if (moves(fresh)) setSetup({ d: fresh.d, step: "cal", fromAdd: true });
  }, [srcs]);
  const startAdd = () => {
    if (learning) {
      armed.current = null;
      fwJob({ type: "cc", line: "learn pedal_off" });
      return;
    }
    armed.current = all.map((p) => p.kind);
    fwJob({ type: "cc", line: "learn pedal" });
  };
  return (
    <div className="fw-exp-midi">
      {shown.length === 0 && <p className="fw-note">No pedals configured.</p>}
      {shown.map((p) => (
        <PedalCard key={p.d} p={p} all={all} settings={settings} labels={labels} targets={targets}
          step={setup?.d === p.d ? setup.step : null}
          onCalibrate={() => setSetup({ d: p.d, step: "cal", fromAdd: false })} onClose={() => close(p.d)} />
      ))}
      <div className="setting">
        <div className="setting-text">
          <span className="setting-label">Add a Pedal</span>
          <span className="setting-description">
            {learning
              ? "Listening: move the pedal, or press the footswitch."
              : model === 3
                ? "An expression pedal or a footswitch: on MIDI (Bluetooth, USB, a MIDI interface) or the Exp / Ctrl jack. Up to 8."
                : "An expression pedal or a footswitch that sends MIDI (Bluetooth, USB, a MIDI interface). Up to 8."}
          </span>
        </div>
        <div className="fw-exp-actions">
          <button className="button button-small" disabled={busy || (!learning && shown.length >= PD_N)} onClick={startAdd}>
            {learning ? "Stop" : "Add a Pedal"}
          </button>
        </div>
      </div>
    </div>
  );
}

function ExpSettings({ settings }: { settings: FwSetting[] }) {
  const targets = useFw((s) => s.ccTargets);
  const labels = useRef<Map<string, string>>(null);
  labels.current ??= targetLabels();
  const sorted = [...targets].sort((a, b) => (labels.current!.get(a) ?? a).localeCompare(labels.current!.get(b) ?? b));
  const values = useFw((s) => s.settings);
  const model = useFwField((f) => Number(f.model) || 0);
  // build 124: the pedals (every pedal shows the page)
  if ("pd1" in values)
    return targets.length > 0 ? (
      <>
        <FollowGlobal />
        <Pedals settings={settings} labels={labels.current} targets={sorted} />
        <p className="setting-description">
          Each control moves from its value at the heel to its value at the toe (in % of the control's range; heel above
          toe turns it round). A preset's own mappings replace the global ones for their state while that preset is
          loaded, unless it follows the global ones (Follow Global, also on the pedal's Preset page), and are saved
          with it.
        </p>
      </>
    ) : null;
  const own = model !== 2;
  return (
    <>
      {own && settings.map((s) => (
        <Row key={rowKey(s)} s={s} />
      ))}
      {targets.length > 0 && (
        <>
          <FollowGlobal />
          {own && <ExpSlot slot={0} labels={labels.current} targets={sorted} />}
          {own && model !== 3 && <ExpSlot slot={1} labels={labels.current} targets={sorted} />}
          <p className="setting-description">
            A mapped slot drives its controls instead of the volume or the wah, each from its value at the heel to its
            value at the toe (in % of the control's range; heel above toe turns it round): add as many as you like. A
            preset's own mappings replace the global ones for their slot while that preset is loaded, unless it follows
            the global ones (Follow Global, also on the pedal's Preset page), and are saved with it. Clear puts the
            slot back to the volume or the wah.
          </p>
        </>
      )}
    </>
  );
}

/** Settings > MIDI CCs (v55): the global map and the current preset's, MIDI learn. */
function MidiCcs({ settings }: { settings: FwSetting[] }) {
  const map = useFw((s) => s.ccMap);
  const targets = useFw((s) => s.ccTargets);
  const busy = useFw((s) => s.busy != null);
  const status = useFwStatus();
  const version = useFw((s) => s.version);
  const learning = status.cc_learn === "1";
  const hasPreset = Number(status.preset ?? 0) > 0;
  const pedalsFw = useFw((s) => "pd1" in s.settings);   // (build 124: pedals, mapped on the Expression pedal page)
  const labels = useRef<Map<string, string>>(null);
  labels.current ??= targetLabels();
  const sorted = [...targets].sort((a, b) => (labels.current!.get(a) ?? a).localeCompare(labels.current!.get(b) ?? b));
  const [add, setAdd] = useState<CcEntry>({ preset: false, cc: 20, target: null, lo: 0, hi: 100, ch: null });
  if (!targets.length) return <p className="fw-note">This firmware has no CC maps (v55 and later).</p>;
  const rows = (pre: boolean) => map.filter((e) => e.preset === pre);
  // build 120: the pedal lists each entry's channel (an older build, or no entries yet: the version says)
  const chans = map.some((e) => e.ch != null) || (map.length === 0 && (buildOf(version) ?? 0) >= 120);
  const cls = chans ? "fw-cc-row fw-cc-ch" : "fw-cc-row";
  return (
    <>
      <div className="settings-buttons">
        <button className="button" disabled={busy} onClick={() => fwJob({ type: "cc", line: learning ? "learn off" : "learn on" })}>
          {learning ? "Stop MIDI Learn" : "MIDI Learn"}
        </button>
        <span className="setting-description">
          {learning ? "Select a control on the pedal's screen, then move a knob on your controller." : "Assign by moving a controller's knob: select the control on the pedal first."}
        </span>
      </div>
      {settings.map((s) => (
        <Row key={rowKey(s)} s={s} />
      ))}
      <FollowGlobal />
      <div className={`${cls} fw-cc-head`}>
        <span>CC</span><span>Control</span><span>At 0</span><span>At 127</span>{chans && <span>Channel</span>}<span>Where</span><span />
      </div>
      {map.length === 0 && <p className="fw-note">Nothing assigned yet: the fixed CCs work as before (80–87 blocks, 64 tap, 68 tuner, 69 scene, …).</p>}
      {[false, true].flatMap((pre) => rows(pre).map((e, i) => <CcRow key={`${pre}-${e.cc}-${e.target}-${i}`} e={e} labels={labels.current!} targets={sorted} hasPreset={hasPreset} busy={busy} chans={chans} />))}
      <div className={cls}>
        <input className="fw-cc-num" type="number" min={0} max={129} aria-label="New assignment: CC number" value={add.cc} disabled={busy}
          title="0..127: a MIDI CC; 128 / 129: the expression pedal's slot A / B"
          onChange={(x) => setAdd({ ...add, cc: Math.max(0, Math.min(129, Math.round(Number(x.target.value) || 0))) })} />
        <select className="select" aria-label="New assignment: control" value={add.target ?? ""} disabled={busy} onChange={(x) => setAdd({ ...add, target: x.target.value || null })}>
          <option value="">{add.preset ? "Nothing (silences the global map's)" : "Choose a control…"}</option>
          {sorted.map((t) => (
            <option key={t} value={t}>{labels.current!.get(t) ?? t}</option>
          ))}
        </select>
        <input className="fw-cc-num" type="number" min={0} max={100} aria-label="New assignment: at 0, percent" value={add.lo} disabled={busy} onChange={(x) => setAdd({ ...add, lo: Math.max(0, Math.min(100, Math.round(Number(x.target.value) || 0))) })} />
        <input className="fw-cc-num" type="number" min={0} max={100} aria-label="New assignment: at 127, percent" value={add.hi} disabled={busy} onChange={(x) => setAdd({ ...add, hi: Math.max(0, Math.min(100, Math.round(Number(x.target.value) || 0))) })} />
        {chans && (add.cc < EXP_CC ? <ChannelPick ch={add.ch ?? 0} busy={busy} onChange={(ch) => setAdd({ ...add, ch })} /> : <span />)}
        <select className="select fw-cc-where" aria-label="New assignment: where" value={add.preset ? "p" : "g"} disabled={busy || !hasPreset} onChange={(x) => setAdd({ ...add, preset: x.target.value === "p" })}>
          <option value="g">Global</option>
          <option value="p">This preset</option>
        </select>
        <button className="button button-small" disabled={busy || (!add.target && !add.preset)} title="Add" aria-label="Add the assignment" onClick={() => fwJob({ type: "cc", line: ccLine({ ...add, ch: chans ? add.ch ?? 0 : null }, "set") })}>
          <PlusIcon size={14} />
        </button>
      </div>
      <p className="setting-description">
        A preset's entries for a CC replace all of the global map's for that CC while the preset is loaded, unless it follows the global map (Follow Global, also on the pedal's Preset page); they are saved with the preset (SAVE). The range turns round when At 0 is higher than At 127.{" "}
        {pedalsFw
          ? "Expression pedals are mapped on the Expression pedal page (P1 S2: pedal 1's state 2); MIDI Learn maps the pedal you move, in the state it's in."
          : "On the full Dual Stomp the expression pedal is mapped the same way, as 128 (slot A) and 129 (slot B), or learnt by moving the pedal while MIDI Learn is on; At 0 is the heel, At 127 the toe."}
      </p>
    </>
  );
}

/** Firmware build 117 (#57): the loaded preset's Per Preset footswitches (a Stomp job set to Per Preset): the setting
 * each flips and its two values, set here or on the pedal (hold the footswitch). A change is an edit of the preset. */
const num = (v: number) => String(Math.round(v * 10000) / 10000);
function PerPreset() {
  const fsMap = useFw((s) => s.fsMap);
  const settings = useFw((s) => s.settings);
  const namSlots = useFw((s) => s.namSlots);
  const irSlots = useFw((s) => s.irSlots);
  const busy = useFw((s) => s.busy != null);
  const status = useFwStatus();
  const known = useFw((s) => s.keys);
  if (!fsMap) return null;
  const hasPreset = Number(status.preset ?? 0) > 0;
  // (what this pedal's firmware has: build 139's second Amp and Cab not on older ones)
  const targets = fsMapTargets((k) => Math.round(Number(status[k] ?? 0)) || 0).filter((t) => known.length === 0 || known.includes(t.key));
  const sides = ["fs_left", "fs_right"].map((k, i) => ({ i, name: i ? "Right" : "Left", pp: Math.round(settings[k] ?? -1) === FS_PER_PRESET }));
  const shown = sides.filter((s) => s.pp || fsMap[s.i]);
  if (!shown.length) return null;
  const send = (i: number, e: FsMapEntry | null) =>
    fwJob({ type: "fsMap", line: e ? `set ${i ? "r" : "l"} ${e.key} ${num(e.first)} ${num(e.second)}` : `clear ${i ? "r" : "l"}` });
  const slots = (key: string) => (key === "amp_model" || key === "amp2_model" ? namSlots : irSlots);
  // a new mapping's two values: Off / On, a list's first two, a slot and the next one saved, a range's two ends
  const pick = (t: FsTarget): FsMapEntry => {
    if (!t.param) {
      const cur = Math.round(Number(status[t.key] ?? 0)) || 0;
      const next = slots(t.key).findIndex((n, j) => n != null && j !== cur);
      return { key: t.key, first: cur, second: next < 0 ? cur : next };
    }
    const p = t.param;
    return { key: t.key, first: p.lo, second: p.fmt === "list" ? Math.min(p.lo + 1, p.hi) : p.hi };
  };
  return (
    <div className="fw-pp">
      <h4 className="fw-pp-title">Per Preset</h4>
      <p className="setting-description">
        {hasPreset
          ? "What a Per Preset footswitch flips in this preset: a press switches between the two values. Save the preset to keep it. On the pedal: hold the footswitch."
          : "Load a preset first: each preset has its own."}
      </p>
      {shown.map(({ i, name }) => {
        const e = fsMap[i];
        const t = e ? targets.find((x) => x.key === e.key) : undefined;
        const value = (which: "first" | "second") => {
          if (!e) return null;
          if (t?.param) {
            return (
              <FwSettingRow param={{ ...t.param, label: which === "first" ? "1st" : "2nd" }} value={e[which]} disabled={busy}
                onChange={(v) => send(i, { ...e, [which]: v })} />
            );
          }
          return (
            <div className="setting">
              <span className="setting-label">{which === "first" ? "1st" : "2nd"}</span>
              <select className="select" aria-label={`${name} footswitch, ${which === "first" ? "1st" : "2nd"} value`} value={Math.round(e[which])} disabled={busy} onChange={(x) => send(i, { ...e, [which]: Number(x.target.value) })}>
                {slots(e.key).map((n, j) => (n != null || j === Math.round(e[which]) ? <option key={j} value={j}>{n ?? `Slot ${j + 1}`}</option> : null))}
              </select>
            </div>
          );
        };
        return (
          <div key={i} className="fw-pp-side">
            <div className="setting">
              <span className="setting-label">{name} Footswitch</span>
              <select className="select" aria-label={`${name} footswitch`} value={e?.key ?? ""} disabled={busy || !hasPreset}
                onChange={(x) => {
                  const nt = targets.find((y) => y.key === x.target.value);
                  send(i, nt ? pick(nt) : null);
                }}>
                <option value="">Not mapped (Hold to map)</option>
                {e && !t && <option value={e.key}>{e.key}</option>}
                {targets.map((y) => (
                  <option key={y.key} value={y.key}>{y.label}</option>
                ))}
              </select>
            </div>
            {value("first")}
            {value("second")}
          </div>
        );
      })}
    </div>
  );
}

function FootswitchSettings({ settings }: { settings: FwSetting[] }) {
  return (
    <>
      {settings.map((s) => (
        <Row key={rowKey(s)} s={s} />
      ))}
      <PerPreset />
    </>
  );
}

/** One action of Settings > Buttons: its buttons, listening on the pedal, or picked here. */
function ButtonRow({ a, editing, onEdit }: { a: ButtonAction; editing: boolean; onEdit: (on: boolean) => void }) {
  const settings = useFw((s) => s.settings);
  const busy = useFw((s) => s.busy != null);
  const status = useFwStatus();
  const name = a.key.slice(4);
  const listening = status.btn_learn === name;
  const mask = a.key in settings ? Math.round(settings[a.key]) : null;
  const [pick, setPick] = useState(0);
  // the pedal's rules: one set per action; a set another action has: a swap; Back and Settings keep theirs
  const apply = (m: number) => {
    if (mask == null || m === mask) return onEdit(false);
    if (!m && a.required) return void tell("A Button Is Needed", `${a.label} needs a button.`);
    const other = BUTTON_ACTIONS.find((x) => x.key !== a.key && Math.round(settings[x.key] ?? -1) === m);
    if (other && !mask && other.required) return void tell("Those Buttons Are Taken", `Those are ${other.label}'s, which needs them.`);
    if (other) fwSet(other.key, mask);
    fwSet(a.key, m);
    onEdit(false);
  };
  return (
    <div className="fw-btn-row">
      <span className="setting-label">{a.label}</span>
      <span className={listening ? "fw-btn-keys fw-btn-listening" : "fw-btn-keys"}>
        {listening ? "Press the button(s) on the pedal…" : mask == null ? "—" : buttonsText(mask)}
      </span>
      <div className="fw-btn-actions">
        <button className="button button-small" disabled={busy || mask == null}
          title="The pedal listens: press the button or buttons for this on it"
          onClick={() => fwJob({ type: "btn", line: listening ? "learn off" : `learn ${name}` })}>
          {listening ? "Stop" : "Listen on the Pedal"}
        </button>
        <button className="button button-small" disabled={busy || mask == null}
          onClick={() => { setPick(mask ?? 0); onEdit(!editing); }}>
          Choose…
        </button>
      </div>
      {editing && (
        <div className="fw-btn-pick">
          {PEDAL_BUTTONS.map((b, i) => (
            <label key={b} className="fw-btn-chip">
              <input type="checkbox" checked={((pick >> i) & 1) === 1} onChange={(e) => setPick(e.target.checked ? pick | (1 << i) : pick & ~(1 << i))} />
              {b}
            </label>
          ))}
          <button className="button button-small" onClick={() => apply(pick)}>Set</button>
          <button className="button button-small" onClick={() => onEdit(false)}>Cancel</button>
        </div>
      )}
    </div>
  );
}

/** Settings > Buttons (v56): what HOME, SYS, SAVE, G-EQ and the module buttons do, alone or together. */
function Buttons({ settings }: { settings: FwSetting[] }) {
  const values = useFw((s) => s.settings);
  const busy = useFw((s) => s.busy != null);
  const [editing, setEditing] = useState<string | null>(null);
  if (!("btn_back" in values)) return <p className="fw-note">This firmware has fixed buttons (v56 and later can map them).</p>;
  const row = (a: ButtonAction) => a.newer && !(a.key in values) ? null : <ButtonRow key={a.key} a={a} editing={editing === a.key} onEdit={(on) => setEditing(on ? a.key : null)} />;
  const changed = BUTTON_ACTIONS.filter((a) => Math.round(values[a.key] ?? a.def) !== a.def);
  const blocks = BUTTON_ACTIONS.findIndex((a) => a.key === "btn_gate"); // the block pages and on/off: after the settings
  return (
    <>
      {BUTTON_ACTIONS.slice(0, blocks).map(row)}
      {settings.map((s) => (
        <Row key={rowKey(s)} s={s} />
      ))}
      {BUTTON_ACTIONS.slice(blocks).map(row)}
      <div className="settings-buttons">
        <button className="button" disabled={busy || !changed.length}
          onClick={async () => (await ask({ title: "Reset the Buttons?", text: "Every button goes back to what it did when the pedal was new.", yes: "Reset Buttons", danger: true, key: "buttons-reset" })) && fwJob({ type: "btn", line: "reset" })}>
          <ArrowCounterClockwiseIcon size={15} /> Reset the Buttons
        </button>
        <span className="setting-description">{changed.length ? `${changed.length} differ from how the pedal came.` : "As the pedal came."}</span>
      </div>
      <p className="setting-description">
        Buttons pressed together do their set's action (each waits 80 ms for the others); a set another action has swaps
        with it. On the pedal: Settings &gt; Buttons, press a row, then the buttons.
      </p>
    </>
  );
}

/** Tap tempo for the drums (issue #12), as in the Drums popup. */
function TapTempo({ disabled }: { disabled: boolean }) {
  const { tap, shown } = useTapTempo();
  return (
    <div className="setting">
      <div className="setting-text">
        <span className="setting-label">Tap Tempo</span>
        <span className="setting-description">{shown != null ? `${shown} BPM` : "Click in time, at least twice"}</span>
      </div>
      <button className="button button-small" disabled={disabled} onClick={tap}>
        Tap
      </button>
    </div>
  );
}

const BT_NAME_MAX = 12;
/** Build 178: what follows "Open Stomp" in the pedal's Bluetooth name, 3 characters a setting (bt_nm1..4, 7 bits each). */
function btName(values: Record<string, number>): string {
  let t = "";
  for (let i = 0; i < BT_NAME_MAX; i++) {
    const c = ((values[`bt_nm${Math.floor(i / 3) + 1}`] ?? 0) >> (7 * (i % 3))) & 127;
    if (!c) break;
    t += String.fromCharCode(c);
  }
  return t;
}
function BluetoothName() {
  const now = useFw((s) => btName(s.settings));
  const busy = useFw((s) => s.busy != null);
  const wireless = useFw((s) => s.transport === "bluetooth");
  const [name, setName] = useState(now);
  useEffect(() => setName(now), [now]);
  const wrong = /[^A-Za-z0-9 _-]/.test(name)
    ? "Letters, digits, spaces, - and _ only."
    : /jme|soran|stompbox/i.test(name)
      ? "JME, SORAN and STOMPBOX can't be in it: they mark a pedal on SORAN's firmware."
      : null;
  return (
    <form
      className="setting"
      onSubmit={(e) => {
        e.preventDefault();
        if (!wrong && !busy && name.trim() !== now) fwJob({ type: "btName", name: name.trim() });
      }}
    >
      <div className="setting-text">
        <label className="setting-label" htmlFor="bt-name">
          Bluetooth Name
        </label>
        <span className="setting-description" id="bt-name-text" role={wrong ? "alert" : undefined}>
          {wrong ?? `Shows as "${`Open Stomp ${name}`.trim()}" on other devices. ${wireless ? "Saving disconnects this pedal: connect it again after about 10 seconds." : "Saving restarts the pedal's Bluetooth."}`}
        </span>
      </div>
      <input id="bt-name" className="bt-name" maxLength={BT_NAME_MAX} value={name} placeholder="Add a name" aria-describedby="bt-name-text" aria-invalid={!!wrong} onChange={(e) => setName(e.target.value)} />
      <button className="button button-small" disabled={busy || !!wrong || name.trim() === now}>
        Save
      </button>
    </form>
  );
}

/** Settings > Drums (v51): start / stop (status `drums=`), tap tempo, then the settings. */
function DrumsSettings({ settings }: { settings: FwSetting[] }) {
  const f = useFwStatus();
  const busy = useFw((s) => s.busy != null);
  const hasTempo = useFw((s) => "dr_bpm" in s.settings);
  const playing = f.drums === "1";
  return (
    <>
      {f.drums != null && (
        <div className="setting">
          <div className="setting-text">
            <span className="setting-label">Drums</span>
            <span className="setting-description">{playing ? "Playing" : "Stopped"}</span>
          </div>
          <button className="button button-small" disabled={busy} onClick={() => fwJob({ type: "drums", on: !playing })}>
            {playing ? "Stop" : "Start"}
          </button>
        </div>
      )}
      {settings.map((s) => (
        <Row key={rowKey(s)} s={s} />
      ))}
      {hasTempo && <TapTempo disabled={busy} />}
    </>
  );
}

/** Display: which shell is in use, where the New Interface's rows are on firmware without shells. */
function ShellInUse() {
  const name = useFw((s) => (s.shells && s.shells.list.find((x) => x.num === activeShell(s.shells!))?.name) ?? "Original");
  return (
    <div className="setting">
      <div className="setting-text">
        <span className="setting-label">Shell</span>
        <span className="setting-description">{name}</span>
      </div>
      <button className="button button-small" onClick={() => setFwUi({ tab: "shells" })}>
        Choose Shell
      </button>
    </div>
  );
}

/** The New Interface's settings before shells: not on the page when the pedal has shells, so not reset from it either. */
const NEW_UI_KEYS = SETTINGS_GROUPS.flatMap((g) => g.settings.filter((s) => s.newUi).map((s) => s.key));

function Reset() {
  const settings = useFw((s) => s.settings);
  const shells = useFw((s) => s.shells != null);
  const busy = useFw((s) => s.busy != null);
  const keys = Object.keys(SETTING_DEFAULTS).filter((k) => k in settings && !(shells && NEW_UI_KEYS.includes(k)));
  const changed = keys.filter((k) => Math.abs(settings[k] - SETTING_DEFAULTS[k]) > 0.002 + 1e-5 * Math.abs(SETTING_DEFAULTS[k]));
  return (
    <section className="settings-group">
      <div className="settings-group-head">
        <h3>Reset All Settings</h3>
        <p>Puts every setting here back to how the firmware starts ({shells ? "presets, models, IRs and shells" : "presets, models and IRs"} stay). {changed.length ? `${changed.length} differ now.` : "All are at their defaults."}</p>
      </div>
      <div className="settings-buttons">
        <button
          className="button"
          disabled={busy || changed.length === 0}
          onClick={async () => {
            if (!(await ask({ title: "Reset All Settings?", text: `${changed.length} setting${changed.length === 1 ? " goes" : "s go"} back to the default, the theme and its custom colours included.`, yes: "Reset Settings", danger: true }))) return;
            for (const k of changed) fwSet(k, SETTING_DEFAULTS[k]);
          }}
        >
          <ArrowCounterClockwiseIcon size={15} /> Reset All Settings
        </button>
      </div>
    </section>
  );
}

/** The pages beside the pedal's own groups, numbered after them. */
const THEME_PAGE = SETTINGS_GROUPS.length;
export const STORAGE_PAGE = SETTINGS_GROUPS.length + 1;
const DOOM_PAGE = SETTINGS_GROUPS.length + 2;

/** Each category's icon in the side panel, by its title. */
const GROUP_ICONS: Record<string, ComponentType<{ size?: number }>> = {
  Footswitches: FootprintsIcon,
  Mixer: MixerIcon,
  Menu: ListIcon,
  "Footswitch lights": LightbulbIcon,
  Buttons: RadioButtonIcon,
  Chain: FlowArrowIcon,
  "Amp and Cab": SpeakerHifiIcon,
  "Expression pedal": SneakerMoveIcon,
  Looper: CassetteTapeIcon,
  Drums: DrumIcon,
  Tuner: GaugeIcon,
  "Global EQ": EqualizerIcon,
  Display: MonitorIcon,
  "Knob and lists": ArrowsClockwiseIcon,
  Audio: SpeakerHighIcon,
  MIDI: PianoKeysIcon,
  "MIDI CCs": SlidersHorizontalIcon,
  Bluetooth: BluetoothIcon,
  USB: UsbIcon,
  Power: BatteryHighIcon,
  Info: InfoIcon,
  "Reset all settings": ArrowCounterClockwiseIcon,
};

export default function FwSettings() {
  const group = useFwUi((s) => s.group);
  const known = useFw((s) => Object.keys(s.settings).length > 0);
  const unsaved = useFw((s) => s.unsaved.length);
  // v62: only the groups this pedal shows (status `model=`, `exp=`); `group` stays an index into SETTINGS_GROUPS, and
  // one this pedal hasn't (another pedal's, say) opens its first instead
  const model = useFwField((f) => Number(f.model) || 0);
  // build 124: a pedal with pedals (its `pd1` setting) shows Expression pedal always
  const expField = useFwField((f) => f.exp?.split(",")[0] ?? null);
  // v73: and a newer build's groups only when the pedal reports their settings
  const values = useFw((s) => s.settings);
  const exp = "pd1" in values ? "1" : expField;
  const shown = SETTINGS_GROUPS.flatMap((x, i) => (groupShown(x, model, exp) && (!x.needs || x.needs in values) ? [i] : []));
  const shells = useFw((s) => s.shells);
  const doom = useFw((s) => (buildOf(s.version) ?? 0) >= DOOM_BUILD);
  const sel = group === THEME_PAGE || group === STORAGE_PAGE || (doom && group === DOOM_PAGE) || shown.includes(group) ? group : shown[0];
  const g = SETTINGS_GROUPS[sel] ?? SETTINGS_GROUPS[0];
  const onPage = useOnPage();
  const go = (to: number) => {
    setFwUi({ group: to });
    // (from the side panel: the new group from its top)
    if (!onPage) document.querySelector(".main")?.scrollTo(0, 0);
  };
  const groups = (
    <nav className="fw-groups" aria-label="Settings groups">
      {/* the pedal's own order, Theme Colours after Display; Info, Storage and Reset (last there too) set apart */}
      {shown.map((i) => {
        const x = SETTINGS_GROUPS[i];
        const GroupIcon = GROUP_ICONS[x.title] ?? GearIcon;
        return (
          <Fragment key={`${x.title}-${i}`}>
            {x.page === "info" && <hr className="fw-groups-rule" />}
            <button
              className={`fw-group ${x.page === "reset" ? "fw-group-danger" : ""}`}
              aria-current={i === sel || undefined}
              onClick={() => go(i)}
            >
              <GroupIcon size={17} />
              {headingCase(x.title)}
            </button>
            {x.title === "Display" && (
              <button className="fw-group" aria-current={sel === THEME_PAGE || undefined} onClick={() => go(THEME_PAGE)}>
                <PaletteIcon size={17} />
                Theme Colours
              </button>
            )}
            {x.page === "info" && (
              <button className="fw-group" aria-current={sel === STORAGE_PAGE || undefined} onClick={() => go(STORAGE_PAGE)}>
                <HardDriveIcon size={17} />
                Storage
              </button>
            )}
            {x.page === "info" && doom && (
              <button className="fw-group" aria-current={sel === DOOM_PAGE || undefined} onClick={() => go(DOOM_PAGE)}>
                <SkullIcon size={17} />
                Doom
              </button>
            )}
          </Fragment>
        );
      })}
    </nav>
  );
  return (
    <div className="fw-page">
      <SideContent title="Pedal Settings">{groups}</SideContent>
      <header className="fw-head">
        <div>
          <h2 className="fw-title">Pedal Settings</h2>
          <p className="fw-sub">The settings on the pedal's own Settings menu, under the same names. Changes are saved on the pedal as you make them.</p>
        </div>
      </header>
      <div className="fw-settings">
        {onPage && groups}
        <div className="fw-group-body">
          {!known && <p className="fw-note">Reading the pedal's settings…</p>}
          {unsaved > 0 && <p className="fw-note">Writing to the pedal's flash a second after the last change…</p>}
          {sel === THEME_PAGE ? (
            <ThemeColours />
          ) : sel === STORAGE_PAGE ? (
            <FwStorage />
          ) : sel === DOOM_PAGE ? (
            <FwDoom />
          ) : g.page === "info" ? (
            <section className="settings-group">
              <div className="settings-group-head">
                <h3>Info</h3>
              </div>
              <InfoRows />
            </section>
          ) : g.page === "reset" ? (
            <Reset />
          ) : (
            <section className="settings-group">
              <div className="settings-group-head">
                <h3>{headingCase(g.title)}</h3>
                {g.page === "geq" && <p>An EQ on the output, after every preset (also on the pedal's EQ button).</p>}
                {g.page === "cc" && <p>Any CC number to any control: one map for the whole pedal, and per preset.</p>}
                {g.page === "buttons" && <p>What each of the pedal's buttons does, or several pressed together (the footswitches: Footswitches).</p>}
                {g.needs === "mix_gtr" && <p>The levels as on the pedal's Mixer; the Mixer (at the foot of the side panel) also has this preset's level and the meters.</p>}
                {g.needs === "def_amp_mode" && <p>What a new Amp and Cab start with: in a new preset, or when you add one to a free chain. Saved presets keep their own.</p>}
              </div>
              {g.page === "geq" ? (
                <GlobalEq settings={g.settings} />
              ) : g.page === "cc" ? (
                <MidiCcs settings={g.settings} />
              ) : g.page === "buttons" ? (
                <Buttons settings={g.settings} />
              ) : g.page === "drums" ? (
                <DrumsSettings settings={g.settings} />
              ) : g.page === "exp" ? (
                <ExpSettings settings={g.settings} />
              ) : g.page === "footswitches" ? (
                <FootswitchSettings settings={g.settings} />
              ) : (
                g.settings.map((s) => (shells && s.key === "new_ui" ? <ShellInUse key={rowKey(s)} /> : <Row key={rowKey(s)} s={s} />))
              )}
              {g.title === "Bluetooth" && "bt_nm1" in values && <BluetoothName />}
            </section>
          )}
        </div>
      </div>
    </div>
  );
}
