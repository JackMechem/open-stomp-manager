// Custom firmware build 77: effect modules. The OD/FX, Mod, Delay and Reverb blocks' types are modules on the pedal
// (open-stomp-firmware analysis/modules-install.md): the firmware's own (factory) ones keep their small numbers and the
// hand-made controls in fwParams.ts; installed ones are stored by their number (0x800000 and up) and bring their own
// knobs (`fxinfo`), kept in od_m0..7 / mod_m0..7 / dly_m0..7 / rev_m0..7 for the main blocks and in a copy's k0..7.
// Firmware without modules (no `fxlist`): the fixed lists, as before.

import type { FwState, FxKnob, FxModule } from "./fw";
import { buildOf } from "./fwData";
import { BLOCKS, type FwBlock, type FwParam, type InstId, type KindId } from "./fwParams";

/** An installed module's number starts here (osfx_abi.h OSFX_NUM_BASE); below it, the factory types. */
export const NUM_BASE = 0x800000;
/** The block kinds as the pedal numbers them (dsp/fx_engine.h K_*), in the order its blocks come. */
export const MODULE_KINDS: { kind: number; block: KindId }[] = [
  { kind: 1, block: "drive" },
  { kind: 5, block: "mod" },
  { kind: 6, block: "delay" },
  { kind: 7, block: "rev" },
];
const UNITS = ["", "%", "dB", "Hz", "ms", "cents", "semitones", "ratio", "list"];
/** The main blocks' keys for a module's knobs. */
const KNOB_PREFIX: Partial<Record<InstId, string>> = { drive: "od_m", mod: "mod_m", delay: "dly_m", rev: "rev_m" };

export const kindNumber = (block: KindId) => MODULE_KINDS.find((k) => k.block === block)?.kind ?? null;
export const kindBlock = (kind: number) => MODULE_KINDS.find((k) => k.kind === kind)?.block ?? null;
/** "OD/FX", "Mod", "Delay", "Reverb" (the pedal's names for the blocks). */
export const kindName = (kind: number) => BLOCKS.find((b) => b.id === kindBlock(kind))?.name ?? "Other";
export const isStereo = (m: { flags: number }) => (m.flags & 2) !== 0;
/** Why a module can't be installed the way the pedal is connected; null: it can. (Over Bluetooth from build 191.) */
export const cableNeeded = (s: FwState): string | null =>
  s.transport === "bluetooth" && (buildOf(s.version) ?? 0) < 191 ? "Installing a module over Bluetooth needs firmware build 191 or later. Update the pedal, or use the USB cable." : null;
export const isInstalledNum = (n: number) => n >= NUM_BASE;

/** About this many instructions per block are 1 % of the pedal's DSP (tools/osfx.py INSTR_PER_PCT, typical). */
export const INSTR_PER_PCT = 2700;
/** A module's cost as the DSP share it takes: "about 2.4 %", or null when it wasn't measured. */
export function dspShare(cost: number): string | null {
  if (!cost) return null;
  const p = cost / INSTR_PER_PCT;
  return `about ${p < 10 ? p.toFixed(1) : Math.round(p)}%`;
}

export function sizeText(bytes: number) {
  return bytes < 1024 ? `${bytes} B` : bytes < 1024 * 1024 ? `${(bytes / 1024).toFixed(1)} KB` : `${(bytes / 1048576).toFixed(1)} MB`;
}

/** Shared storage (`big`: the largest file that fits now): why this one can't be installed, or null. */
/** `all`: models and IRs share it too (build 195). */
export function noRoom(big: number | null | undefined, size: number, what: "effect" | "shell", all: boolean): string | null {
  if (big == null || size <= big) return null;
  const first = all ? "Delete a model, IR, effect or shell first" : "Delete an installed effect or shell first";
  if (big === 0) return `the pedal's storage${all ? "" : " for effects and shells"} is full. ${first}`;
  return `there isn't enough room on the pedal. It's ${sizeText(size)}, and the largest ${what} that fits now is ${sizeText(big)}. ${first}`;
}

/** The key for knob j of a module in this block or copy. */
export const knobKey = (id: InstId, j: number) => (KNOB_PREFIX[id] ? `${KNOB_PREFIX[id]}${j}` : `${id}_k${j}`);

/** A module's knob as a control. */
export function knobParam(k: FxKnob, key: string): FwParam {
  const unit = UNITS[k.unit] ?? "";
  if (unit === "list" || k.labels.length > 0) {
    const labels = k.labels.length > 0 ? k.labels : Array.from({ length: Math.round(k.hi - k.lo) + 1 }, (_, i) => String(Math.round(k.lo) + i));
    return { key, label: k.name, lo: Math.round(k.lo), hi: Math.round(k.lo) + labels.length - 1, fmt: "list", step: 1, labels, def: Math.round(k.def) };
  }
  const log = k.taper === 1 && k.lo > 0;
  const span = k.hi - k.lo;
  // log: knob positions; linear: a value step (whole numbers for wide ranges: ms, cents)
  const step = log ? 200 : unit === "%" && span <= 2 ? 0.01 : span >= 50 ? 1 : span / 100;
  return { key, label: k.name, lo: k.lo, hi: k.hi, fmt: "fx", step, unit, log, def: k.def };
}

/** One entry of a block's Type list. */
export interface TypeChoice {
  value: number;
  label: string;
  /** The module it is (null: firmware without modules, or not on the pedal). */
  module: FxModule | null;
  /** The preset uses a type that isn't offered (a module not on the pedal, a hidden factory type). */
  missing?: boolean;
}

/** The pedal's modules of this block's kind; null: use the fixed list (firmware without modules, or a pedal that lists
 * none of this kind at all: no factory pack, as in the emulator). */
function ofKind(block: FwBlock, modules: FxModule[] | null): FxModule[] | null {
  const kind = kindNumber(block.kind);
  const mine = kind == null ? [] : (modules ?? []).filter((m) => m.kind === kind);
  return mine.length ? mine : null;
}

/**
 * The Type list of a block or copy: the factory types not hidden, at their small numbers (the app's names for them),
 * then the installed modules by name. The current value, when it is none of them, comes last as "Missing: <num>" (or
 * a hidden factory type by name). Without modules (null): the block's fixed list.
 */
export function typeChoices(block: FwBlock, modules: FxModule[] | null, current: number | null): TypeChoice[] {
  const fixed = block.type?.labels ?? [];
  const list = ofKind(block, modules);
  let out: TypeChoice[];
  if (!list) {
    out = fixed.map((label, i) => ({ value: i, label, module: null }));
  } else {
    const mine = list.filter(shown);
    const factory = mine.filter((m) => !isInstalledNum(m.val)).sort((a, b) => a.val - b.val);
    const installed = mine.filter((m) => isInstalledNum(m.val)).sort((a, b) => a.name.localeCompare(b.name));
    out = [];
    for (const m of [...factory, ...installed]) if (!out.some((c) => c.value === m.val)) out.push({ value: m.val, label: label(fixed, m), module: m });
  }
  if (current != null && !out.some((c) => c.value === current)) out.push({ value: current, label: typeName(block, modules, current), module: null, missing: true });
  return out;
}

/** In the Type lists: not hidden, and not a factory module an installed one replaces. */
const shown = (m: FxModule) => m.where === "factory" || m.where === "installed";
/** A module's name in a Type list: a factory type by the app's own name for it (as the pedal does), else the module's. */
const label = (fixed: readonly string[], m: FxModule) => (!isInstalledNum(m.val) && m.where !== "installed" ? fixed[m.val] : null) ?? m.name;

/** A type value's name: a factory type's, a module's, "<name> (deleted)", or "Missing: <num>" when the pedal hasn't it. */
export function typeName(block: FwBlock, modules: FxModule[] | null, t: number): string {
  const fixed = block.type?.labels ?? [];
  const list = ofKind(block, modules);
  if (!list) return fixed[t] ?? (isInstalledNum(t) ? `Missing: ${t}` : "?");
  const mine = list.filter((x) => x.val === t);
  const m = mine.find(shown);
  if (m) return label(fixed, m);
  const hidden = mine.find((x) => x.where === "hidden");
  if (hidden) return `${label(fixed, hidden)} (deleted)`;
  return `Missing: ${t}`;
}

/** The module a type value plays in this block, if it is an installed one with its own knobs. */
export function installedModule(block: FwBlock, modules: FxModule[] | null, t: number): FxModule | null {
  const kind = kindNumber(block.kind);
  if (!modules || kind == null || !isInstalledNum(t)) return null;
  return modules.find((m) => m.kind === kind && m.val === t && m.where === "installed") ?? null;
}

/** The controls of type `t`: a factory type's hand-made ones; an installed module's knobs; none for a missing one. */
export function typeParams(block: FwBlock, modules: FxModule[] | null, t: number): FwParam[] {
  if (!isInstalledNum(t)) return block.type && t > block.type.hi ? [] : block.params(t);
  const m = installedModule(block, modules, t);
  return m ? m.knobs.slice(0, 8).map((k, j) => knobParam(k, knobKey(block.id, j))) : [];
}
