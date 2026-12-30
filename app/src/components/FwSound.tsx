// Custom firmware: the sound on the pedal. The active preset (save, save as), the chain in its order
// (click to edit, the light to switch on / off, drag to reorder) and the selected block's controls: its type,
// model or IR, and that type's knobs. Values come from the status line, which lists only the selected types'
// knobs, so another type's knobs show once it is selected. Scenes (v42): four sounds in one preset, switched in
// place; edits go to the scene in use and Save stores all four. The looper (v45) under the meters. A free chain
// (v58): up to 12 blocks in any order, copies included, added and removed here. Build 83: the Split's two rows, in a
// box after its tile (drag blocks in, out and between them; each row's own Add), its Merge on the Split's page.

import { Fragment, useEffect, useRef, useState } from "react";
import { useReveal } from "./useReveal";
import { DRAG_START } from "../controls";
import { FunnelSimpleIcon, InfoIcon, TrashIcon, WaveformIcon, XCircleIcon, XIcon } from "@phosphor-icons/react";
import { chainOrder, chainRows, fwJob, fwNormalize, fwSet, isFreeChain, normalizeOf, num, setFwUi, useFw, useFwStatus, useFwUi, type FxModule } from "../fw";
import {
  ADD_KINDS,
  BLOCKS,
  CHAIN_MAX,
  EQ_PRESETS,
  FOOTSWITCH_MODES,
  INSTANCES,
  instBlock,
  instNames,
  kindMax,
  kindOf,
  LOOP_STATES,
  loopSeconds,
  matchEqPreset,
  monoKey,
  nextOfKind,
  PATHS,
  ROW_MAX,
  rowKey,
  rowOk,
  stereoKinds,
  PRESET_VALUES,
  SCENES,
  SLOT_PICKERS,
  SLOT_LOADED,
  isSlotBlock,
  type SlotBlock,
  WAH_BLOCK,
  listParam,
  formatValue,
  PRESET_VOLUME,
  NORMALIZE,
  type KindId,
  type FwBlock,
  type FwParam,
  type InstId,
} from "../fwParams";
import { FwControl, FwSwitch, useChangeFlash } from "./FwControls";
import Picker from "./Picker";
import { announce } from "../announce";
import { LevelMeter } from "./FwMixer";
import { blockDspText, meterText, parseBlockDsp, parseLvb } from "../fwLevels";
import FwEq from "./FwEq";
import { locate, models, switchModel } from "../fwSlots";
import { installedModule, isInstalledNum, isStereo, typeChoices, typeName, typeParams } from "../fwModules";
import "./Chain.css";
import "./CurrentPreset.css";
import "./Detail.css";
import { ask } from "../dialogs";
import { buildOf } from "../fwData";

const two = (n: number) => String(n).padStart(2, "0");

/** Which keys the firmware has (all, until its help reply is in). */
function useHas() {
  const keys = useFw((s) => s.keys);
  return (key: string) => keys.length === 0 || keys.includes(key);
}

/** The pedal's firmware build, for what its chain may hold (fwParams kindMax, rowOk): the `version` reply's; without
 * one (Bluetooth), the newest if it knows the second Amp's key (or no keys are known yet), else an older build. */
function usePedalBuild() {
  const version = useFw((s) => s.version);
  const keys = useFw((s) => s.keys);
  return buildOf(version) ?? (keys.length === 0 || keys.includes("amp2") ? Infinity : 0);
}

/** A slim bar at the top while the Sound page's Save is scrolled away: the preset, unsaved or not, and Save. */
function StickySave() {
  const f = useFwStatus();
  const presets = useFw((s) => s.presets);
  const busy = useFw((s) => s.busy != null);
  const shown = useFwUi((s) => s.headerHidden);
  const preset = num(f, "preset") ?? 0;
  if (!shown || preset <= 0) return <div className="fw-sticky" />;
  const name = presets[preset - 1];
  const edited = f.edited === "1";
  return (
    <div className="fw-sticky">
      <div className="fw-sticky-save">
        <span className="fw-sticky-name">
          <span className="current-label">P{two(preset)}</span> {name ?? "…"}
          {edited && (
            <span className="fw-sticky-edited">
              <span className="current-dot" /> Unsaved changes
            </span>
          )}
        </span>
        <button
          className={`button button-small ${edited ? "button-primary" : ""}`}
          disabled={busy}
          title={`Save into preset ${two(preset)} (Ctrl+S)`}
          onClick={() => fwJob({ type: "savePreset", preset: preset - 1, name: name ?? "" })}
        >
          Save
        </button>
      </div>
    </div>
  );
}

function Current() {
  const f = useFwStatus();
  const presets = useFw((s) => s.presets);
  const busy = useFw((s) => s.busy != null);
  const preset = num(f, "preset") ?? 0;
  const edited = f.edited === "1";
  const name = preset > 0 ? presets[preset - 1] : null;
  const canSave = preset > 0 && !busy;
  const save = () => canSave && fwJob({ type: "savePreset", preset: preset - 1, name: name ?? "" });

  // Ctrl+S (⌘S) saves the changes into the active preset
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") {
        e.preventDefault();
        save();
      }
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  });

  // once Save scrolls under the tab bar, the tab bar shows it (StickySave)
  const head = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const el = head.current;
    if (!el) return;
    const io = new IntersectionObserver(([e]) => setFwUi({ headerHidden: !e.isIntersecting }), { rootMargin: "-60px 0px 0px 0px" });
    io.observe(el);
    return () => {
      io.disconnect();
      setFwUi({ headerHidden: false });
    };
  }, []);

  const level = num(f, "level");
  const fsMode = num(f, "fs_mode");
  const input = f.in;
  // build 92: the preset's own volume (the Mixer's This preset), when it isn't 0 dB
  const pvol = num(f, PRESET_VOLUME.key);
  return (
    <>
    <header className="current">
      <div className="current-main">
        <div className="current-meta">
          <span className="current-label">{preset > 0 ? `P${two(preset)}` : "No preset loaded"}</span>
          {pvol != null && Math.abs(pvol) >= 0.25 && (
            <span className="current-volume" title="This preset's volume (Mixer), apart from the master knob">
              Volume {formatValue(PRESET_VOLUME, pvol)}
            </span>
          )}
          {edited && (
            <span className="current-unsaved">
              <span className="current-dot" /> Unsaved changes
            </span>
          )}
        </div>
        <h1 className="current-name">{name ?? (preset > 0 ? "…" : "Unsaved sound")}</h1>
      </div>
      <div className="current-side">
        <div className="current-actions" ref={head}>
          {/* the scenes on the title's line, by Save (which stores all four) */}
          <Scenes />
          <button
            className="button"
            disabled={busy}
            onClick={() => setFwUi({ dialog: { kind: "save", preset: Math.max(0, preset - 1), name: name ?? "" } })}
          >
            Save As…
          </button>
          <button className={`button ${edited ? "button-primary" : ""}`} disabled={!canSave} title={preset > 0 ? (edited ? `Save into preset ${two(preset)} (Ctrl+S)` : `No unsaved changes; saves the sound as it is now into preset ${two(preset)} (Ctrl+S)`) : undefined} onClick={save}>
            Save
          </button>
        </div>
      </div>
    </header>
    {/* what's playing now, apart from the preset: the master level, the input and the looper */}
    <div className="fw-live">
      {/* the master knob: read here, set on the pedal, so a value rather than a bar that looks draggable */}
      <span className="fw-stat" title="The pedal's master knob (not part of presets; set on the pedal)">
        <span className="fw-meter-label">Master</span>
        <span className="fw-stat-value">{level == null ? "—" : `${Math.round(level * 100)}%`}</span>
      </span>
      <Meter
        label="Input"
        title="Input peak over the last 0.2 s"
        frac={input && input !== "-inf" ? Math.max(0, (parseFloat(input) + 60) / 60) : 0}
        text={!input ? "—" : input === "-inf" ? "Silent" : `${parseFloat(input).toFixed(1)} dB`}
        hot={input != null && parseFloat(input) > -1}
      />
      <Looper />
      {fsMode != null && FOOTSWITCH_MODES[fsMode] && (
        <span className="fw-stat" title="What the footswitches do now (Pedal Settings › Footswitches)">
          <span className="fw-meter-label">Footswitches</span>
          <span className="fw-stat-value">{FOOTSWITCH_MODES[fsMode]}</span>
        </span>
      )}
    </div>
    </>
  );
}

/**
 * The preset's four scenes (v42, status `scene=`; absent before v42), switched in place. Scenes 2..4 are stored as
 * their differences from scene 1, in the room the preset's record leaves (`scene_vals=`: how many it holds now).
 */
function Scenes() {
  const f = useFwStatus();
  const keys = useFw((s) => s.keys.length);
  // v58: a preset holds only the values that differ from the defaults, so the room left isn't known here
  const sparse = useFw((s) => s.keys.includes("chain_free"));
  const busy = useFw((s) => s.busy != null);
  const scene = num(f, "scene");
  if (scene == null) return null;
  const stored = num(f, "scene_vals") ?? 0;
  const room = keys > 0 && !sparse ? PRESET_VALUES - keys : null;
  return (
    <div className="fw-scenes">
      <span
        className="fw-scenes-label"
        title={`Four sounds in this preset. Edits go to the scene in use; Save stores all four.${stored > 0 ? ` ${stored}${room != null ? ` of ${room}` : ""} values are saved in scenes 2–4.` : ""}`}
      >
        Scene
      </span>
      <div
        className="choice-options"
        role="radiogroup"
        aria-label="Scene"
        title="Four sounds in this preset, switched without a gap (the amp model, the IR and the chain are shared). Edits go to the scene in use; Save stores all four."
      >
        {Array.from({ length: SCENES }, (_, i) => (
          <button key={i} role="radio" aria-checked={i + 1 === scene} disabled={busy} onClick={() => i + 1 !== scene && fwJob({ type: "scene", scene: i })}>
            {i + 1}
          </button>
        ))}
      </div>
    </div>
  );
}

/**
 * The looper (v45; status `loop=` absent before): its state, where it is, and the footswitches' jobs as buttons. A is
 * record / play / overdub, B stop / play (main.c lab_fs, analysis/looper.md).
 */
function Looper() {
  const f = useFwStatus();
  const busy = useFw((s) => s.busy != null);
  const overdubAfter = useFw((s) => (s.settings.loop_after ?? 0) > 0.5);
  const state = f.loop;
  if (state == null) return null;
  const len = num(f, "loop_len_ms");
  const pos = num(f, "loop_pos_ms");
  const undo = num(f, "loop_undo") ?? 0;
  const canUndo = (undo & 1) !== 0;
  const canRedo = (undo & 2) !== 0;
  const a = state === "empty" ? "Record" : state === "rec" ? (overdubAfter ? "Overdub" : "Play") : state === "play" ? "Overdub" : "Play";
  const b = state === "stop" ? "Play" : "Stop";
  const go = (action: "a" | "b" | "undo" | "clear") => fwJob({ type: "loop", action });
  const time = state === "rec" ? loopSeconds(pos) : state === "empty" ? "" : `${loopSeconds(pos)} / ${loopSeconds(len)}`;
  return (
    <div className="fw-looper" title="The pedal's looper: one mono loop up to 151 s, one level of undo (Pedal Settings › Looper)">
      <span className="fw-meter-label">Looper</span>
      <span className="fw-looper-state">{LOOP_STATES[state] ?? state}</span>
      {/* where it is in the loop: only once there is one */}
      {state !== "empty" && (
        <span className={`fw-meter-bar ${state === "rec" || state === "dub" ? "fw-meter-hot" : ""}`}>
          <span style={{ width: `${len && pos != null && state !== "rec" ? Math.max(0, Math.min(1, pos / len)) * 100 : state === "rec" ? 100 : 0}%` }} />
        </span>
      )}
      <div className="fw-looper-row">
        {time && <span className="fw-looper-time">{time}</span>}
        <div className="fw-looper-buttons">
          <button className="button button-small" disabled={busy} title="Record / play / overdub (the left looper footswitch)" onClick={() => go("a")}>
            {a}
          </button>
          {state !== "empty" && (
            <button className="button button-small" disabled={busy} title="Stop / play (the right looper footswitch)" onClick={() => go("b")}>
              {b}
            </button>
          )}
          {/* undo and clear only once there's a loop to undo or clear */}
          {(canUndo || canRedo) && (
            <button className="button button-small button-quiet" disabled={busy} title="Undo or redo the last overdub (hold the left looper footswitch)" onClick={() => go("undo")}>
              {canRedo && !canUndo ? "Redo" : "Undo"}
            </button>
          )}
          {state !== "empty" && (
            <button className="button button-small button-danger-quiet" disabled={busy} title="Clear the loop (hold the right looper footswitch)" onClick={() => go("clear")}>
              Clear
            </button>
          )}
        </div>
      </div>
    </div>
  );
}

function Meter({ label, title, frac, text, hot }: { label: string; title: string; frac: number; text: string; hot?: boolean }) {
  return (
    <div className="fw-meter" title={title}>
      <span className="fw-meter-label">{label}</span>
      <span className={`fw-meter-bar ${hot ? "fw-meter-hot" : ""}`}>
        <span style={{ width: `${Math.max(0, Math.min(1, frac)) * 100}%` }} />
      </span>
      <span className="fw-meter-value">{text}</span>
    </div>
  );
}

/** What a block's tile says: its type (build 77: a module's name), model or IR, or its main setting. */
export function summary(b: FwBlock, f: Record<string, string>, nam: (string | null)[], ir: (string | null)[], modules: FxModule[] | null): string {
  if (b.type) {
    const t = num(f, b.type.key);
    return t == null ? "—" : typeName(b, modules, Math.round(t));
  }
  if (isSlotBlock(b.id)) return slotName(b.id, f, nam, ir);
  if (b.id === "gate") {
    const t = num(f, "gate_thresh");
    return t == null ? "—" : `${Math.round(t)} dB`;
  }
  return "";
}

function slotName(id: SlotBlock, f: Record<string, string>, nam: (string | null)[], ir: (string | null)[]) {
  const loaded = f[SLOT_LOADED[id]];
  if (loaded === "LOADFAIL") return "Didn't load";
  if (loaded === "none") return "None";
  const i = num(f, SLOT_PICKERS[id]);
  if (i == null) return "—";
  const n = Math.round(i);
  const slots = kindOf(id) === "amp" ? nam : ir;
  // the USB upload's entry is the slot count (50 before v38, 100 from v38)
  if (slots.length > 0 && n === slots.length) return `USB: ${loaded?.replace(/_/g, " ") ?? ""}`;
  return slots[n] ?? loaded?.replace(/_/g, " ") ?? "—";
}

function moveTo(order: InstId[], id: InstId, to: number) {
  const out = order.filter((m) => m !== id);
  out.splice(Math.max(0, Math.min(to, out.length)), 0, id);
  return out;
}

/**
 * Make the preset's chain free or fixed (v58; v59: the Preset page on the pedal), after saying what that drops: a free
 * chain starts with the blocks that are on; a fixed one has the eight (copies leave, blocks not in it come back off),
 * v60e: and the Wah while Settings › Chain › Wah in fixed chains is on (one not in the chain comes in first, off).
 */
async function setChainMode(f: Record<string, string>, toFree: boolean, wahFixed: boolean) {
  const live = chainOrder(f);
  const names = instNames(live);
  if (toFree) {
    const off = live.filter((id) => (num(f, instBlock(id).on) ?? 0) < 0.5).map((id) => names[id]);
    if (off.length && !(await ask({ title: "Make the Chain Free?", text: `A free chain starts with the blocks that are on, so ${off.join(", ")} will leave this preset's chain.`, yes: "Make Free", key: "chain-free" }))) return;
  } else {
    const kept = (id: InstId) => BLOCKS.some((b) => b.id === id) || (wahFixed && id === "wah");
    const copies = live.filter((id) => !kept(id)).map((id) => names[id]);
    const out = [...BLOCKS, ...(wahFixed ? [WAH_BLOCK] : [])].filter((b) => !live.includes(b.id)).map((b) => b.name);
    const lost = [copies.length ? `${copies.join(", ")} leave it` : "", out.length ? `${out.join(", ")} come back switched off` : ""].filter(Boolean);
    const has = wahFixed ? "the eight blocks once each, and the Wah" : "the eight blocks once each";
    if (lost.length && !(await ask({ title: "Make the Chain Fixed?", text: `A fixed chain has ${has}: ${lost.join("; ")}.`, yes: "Make Fixed", key: "chain-fixed" }))) return;
  }
  fwJob({ type: "chainAction", action: toFree ? "free" : "fixed" });
}

/** A free chain's Add list (chain.h add_label): "Delay", "Delay (2 of 3)", "Amp (in the chain)"; a row's: what may go in it. */
function addItems(order: InstId[], row = false, build = Infinity) {
  return ADD_KINDS.map((b, i) => {
    const n = order.filter((x) => kindOf(x) === b.kind).length;
    const m = kindMax(b.kind, build);
    const label = n === 0 ? b.name : m === 1 ? `${b.name} (in the chain)` : `${b.name} (${n} of ${m})`;
    return { value: i, label, disabled: n >= m || (row && !rowOk(b.id, build)) };
  }).filter((x) => !row || rowOk(ADD_KINDS[x.value].id, build));
}

/** Build 83: the chain as the main chain (the Split one block in it) and the Split's rows A and B. */
type Lanes = { main: InstId[]; a: InstId[]; b: InstId[] };
const lanesOf = (order: InstId[], rows: Partial<Record<InstId, 0 | 1 | 2>>): Lanes => ({
  main: order.filter((x) => !rows[x]),
  a: order.filter((x) => rows[x] === 1),
  b: order.filter((x) => rows[x] === 2),
});
/** The pedal's order: the rows right after the Split, A then B. */
function joinLanes(l: Lanes): InstId[] {
  const i = l.main.indexOf("split");
  return i < 0 ? [...l.main, ...l.a, ...l.b] : [...l.main.slice(0, i + 1), ...l.a, ...l.b, ...l.main.slice(i + 1)];
}
const laneOf = (l: Lanes, id: InstId): 0 | 1 | 2 => (l.a.includes(id) ? 1 : l.b.includes(id) ? 2 : 0);
const without = (l: Lanes, id: InstId): Lanes => ({ main: l.main.filter((x) => x !== id), a: l.a.filter((x) => x !== id), b: l.b.filter((x) => x !== id) });
const lanesKey = (l: Lanes) => `${l.main.join()}|${l.a.join()}|${l.b.join()}`;
/** Lane `n`'s blocks (0: the main chain, 1: row A, 2: row B), and the lanes with lane `n` replaced. */
const LANE = ["main", "a", "b"] as const;
const lane = (l: Lanes, n: 0 | 1 | 2) => l[LANE[n]];
const withLane = (l: Lanes, n: 0 | 1 | 2, list: InstId[]): Lanes => ({ ...l, [LANE[n]]: list });

function Chain() {
  const f = useFwStatus();
  const nam = useFw((s) => s.namSlots);
  const modules = useFw((s) => s.modules);
  const ir = useFw((s) => s.irSlots);
  const busy = useFw((s) => s.busy != null);
  const picked = useFwUi((s) => s.block);
  const has = useHas();
  const build = usePedalBuild();
  const liveOrder = chainOrder(f);
  const live = lanesOf(liveOrder, chainRows(f, liveOrder));
  // build 92: each block's input and output level (status lvb=, while Level meters is on)
  const lvb = parseLvb(f.lvb);
  const bdsp = parseBlockDsp(f.bdsp);
  // (as Detail: a block out of the chain shows the first one in it)
  const selected = liveOrder.includes(picked) ? picked : liveOrder[0];
  // v58: a preset's chain is fixed (the eight) or free (absent before v58: always fixed)
  const modes = has("chain_free") && f.chain_free != null;
  const free = isFreeChain(f);
  // v60e: Settings › Chain › Wah in fixed chains (absent before v60e: no Wah)
  const wahFixed = useFw((s) => (s.settings.wah_fixed ?? 0) > 0.5);
  const [drag, setDrag] = useState<{ id: InstId; lanes: Lanes } | null>(null);
  const [sent, setSent] = useState<Lanes | null>(null);
  const press = useRef<{ id: InstId; x: number; y: number } | null>(null);
  const dragged = useRef(false);
  const ref = useRef<HTMLDivElement>(null);
  const laneRefs = [useRef<HTMLDivElement>(null), useRef<HTMLDivElement>(null)];
  const [cols, setCols] = useState(99);
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    // the grid's own column count (auto-fit), so a row's first block is never wired to the row above
    const ro = new ResizeObserver(() => setCols(Math.max(1, getComputedStyle(el).gridTemplateColumns.split(" ").filter(Boolean).length)));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  useEffect(() => setSent(null), [lanesKey(live)]);
  useEffect(() => {
    if (!sent) return;
    const t = setTimeout(() => setSent(null), 2000);
    return () => clearTimeout(t);
  }, [sent]);

  const lanes = drag?.lanes ?? sent ?? live;
  const order = joinLanes(lanes);
  const split = lanes.main.includes("split");
  const names = instNames(order);
  /**
   * Send a new arrangement. A block that changed rows gets its row first (the pedal places it in its row by its
   * place, and the order then puts it where it was dropped); a new block's row after the order (out of the chain, the
   * pedal clears a row).
   */
  const commit = (next: Lanes, row?: { id: InstId; lane: 0 | 1 | 2; added?: boolean }) => {
    const nextOrder = joinLanes(next);
    const moved = row && !row.added && row.lane !== laneOf(live, row.id);
    if (!moved && !row?.added && nextOrder.join() === liveOrder.join()) return;
    if (moved) fwSet(rowKey(row.id), row.lane);
    if (nextOrder.join() !== liveOrder.join()) fwJob({ type: "chain", order: nextOrder });
    if (row?.added && row.lane) fwSet(rowKey(row.id), row.lane);
    setSent(next);
  };
  // as the pedal's Add (chain.h chain_add): the kind's next block, at the end (of the chain or a row), switched on
  const add = (kind: KindId, to: 0 | 1 | 2 = 0) => {
    const id = nextOfKind(kind, order, build);
    if (!id || order.length >= CHAIN_MAX) return;
    commit(withLane(lanes, to, [...lane(lanes, to), id]), { id, lane: to, added: true });
    fwSet(instBlock(id).on, 1);
    setFwUi({ block: id });
  };
  // (the Split: its rows' blocks stay, in the main chain)
  const remove = (id: InstId) => commit(id === "split" ? { main: order.filter((x) => x !== id), a: [], b: [] } : without(lanes, id));
  const nudge = (id: InstId, by: number) => {
    const l = laneOf(lanes, id);
    const list = lane(lanes, l);
    const at = Math.max(0, Math.min(list.length - 1, list.indexOf(id) + by));
    commit(withLane(lanes, l, moveTo(list, id, at)));
    announce(`${names[id]}, ${l === 0 ? "" : `row ${l === 1 ? "A" : "B"}, `}position ${at + 1} of ${list.length}`);
  };
  /** Where a dragged block lands: in a row's box (blocks that may go there, a row with room), else the main chain. */
  const dropAt = (id: InstId, x: number, y: number): Lanes => {
    const base = without(lanes, id);
    const from = laneOf(lanes, id);
    const insert = (list: InstId[], els: Element[]) => {
      let at = list.length;
      for (const el of els) {
        const r = el.getBoundingClientRect();
        const k = list.indexOf((el as HTMLElement).dataset.id as InstId);
        if (k >= 0 && (y < r.top - 6 || (y <= r.bottom + 6 && x < r.left + r.width / 2))) { at = k; break; }
      }
      return [...list.slice(0, at), id, ...list.slice(at)];
    };
    if (split && rowOk(id, build)) {
      for (const l of [1, 2] as const) {
        const box = laneRefs[l - 1].current?.getBoundingClientRect();
        const list = lane(base, l);
        if (!box || x < box.left || x > box.right || y < box.top - 6 || y > box.bottom + 6) continue;
        if (list.length >= ROW_MAX && from !== l) break;
        const els = Array.from(laneRefs[l - 1].current!.querySelectorAll("[data-id]")).filter((e) => (e as HTMLElement).dataset.id !== id);
        const next = insert(list, els);
        return withLane(base, l, next);
      }
    }
    const els = Array.from(ref.current?.querySelectorAll(":scope > [data-main]") ?? []).filter((e) => (e as HTMLElement).dataset.id !== id);
    // (the nearest main block: before it, or after it right of its middle)
    let best: { k: number; after: boolean } | null = null;
    let dist = Infinity;
    for (const el of els) {
      const r = el.getBoundingClientRect();
      const d = Math.hypot(x - (r.left + r.width / 2), y - (r.top + r.height / 2));
      const k = base.main.indexOf((el as HTMLElement).dataset.id as InstId);
      if (k >= 0 && d < dist) [best, dist] = [{ k, after: x > r.left + r.width / 2 }, d];
    }
    const at = best ? best.k + (best.after ? 1 : 0) : base.main.length;
    return { ...base, main: [...base.main.slice(0, at), id, ...base.main.slice(at)] };
  };

  const pointer = (id: InstId) => ({
    onPointerDown: (e: React.PointerEvent) => {
      dragged.current = false;
      if (e.button !== 0 || (e.target as HTMLElement).closest(".block-light, .fw-block-remove, .picker")) return;
      press.current = { id, x: e.clientX, y: e.clientY };
    },
    onPointerMove: (e: React.PointerEvent) => {
      const p = press.current;
      if (!p || (!drag && Math.hypot(e.clientX - p.x, e.clientY - p.y) < DRAG_START)) return;
      if (!drag) {
        (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
        window.getSelection()?.removeAllRanges();
      }
      const next = dropAt(p.id, e.clientX, e.clientY);
      if (!drag || lanesKey(next) !== lanesKey(drag.lanes)) setDrag({ id: p.id, lanes: next });
    },
    onPointerUp: () => {
      press.current = null;
      if (!drag) return;
      dragged.current = true;
      commit(drag.lanes, { id: drag.id, lane: laneOf(drag.lanes, drag.id) });
      setDrag(null);
    },
    onPointerCancel: () => {
      press.current = null;
      setDrag(null);
    },
  });
  const tile = (id: InstId) => {
    const b = instBlock(id);
    const on = (num(f, b.on) ?? 0) > 0.5;
    return (
      <Tile
        block={b}
        name={names[id]}
        on={on}
        text={id === "split" ? `A: ${lanes.a.length}, B: ${lanes.b.length}` : summary(b, f, nam, ir, modules)}
        selected={id === selected}
        levels={lvb ? (lvb.get(id) ?? null) : undefined}
        dsp={on ? bdsp?.get(INSTANCES.indexOf(id)) : undefined}
        onPick={() => {
          if (dragged.current) dragged.current = false;
          else setFwUi({ block: id });
        }}
        onNudge={(by) => nudge(id, by)}
        onRemove={free && !busy ? () => remove(id) : undefined}
      />
    );
  };

  let col = 0;
  return (
    <section className="chain-section" aria-label="Signal chain">
      <div className="chain-head">
        <h2 className="section-title">Signal Chain</h2>
        {modes && (
          <div className="choice-options fw-chain-mode" role="radiogroup" aria-label="Chain" title={`Fixed: the eight blocks${wahFixed ? " and the Wah" : ""}, each on or off. Free: up to 12 blocks in any order, copies included (the Preset page on the pedal: Home's gear).`}>
            {["Fixed", "Free"].map((m, i) => (
              <button key={m} role="radio" aria-checked={free === (i === 1)} disabled={busy} onClick={() => free !== (i === 1) && setChainMode(f, i === 1, wahFixed)}>
                {m}
              </button>
            ))}
          </div>
        )}
        {modes && (
          <span
            className="fw-chain-count"
            title={free ? `Up to ${CHAIN_MAX} blocks: one Gate, Wah and Split, up to two Amps, Cabs and Reverbs (one Amp and Cab before firmware 1.2.0), up to three OD/FX, EQ, Mod and Delay` : undefined}
          >
            {free ? `${order.length} of ${CHAIN_MAX} blocks` : "The eight blocks in their places"}
          </span>
        )}
        {free && (
          <button
            className="button button-small button-danger-quiet fw-chain-clear flush-end"
            disabled={busy || order.length === 0}
            title={order.length === 0 ? "The chain is already empty" : "Take every block out of this preset's chain"}
            onClick={async () => (await ask({ title: "Clear the Chain?", text: "Every block comes out of this preset's chain. Nothing is saved until you save the preset.", yes: "Clear Chain", danger: true, key: "chain-clear" })) && fwJob({ type: "chainAction", action: "clear" })}
          >
            <XCircleIcon size={14} /> Clear Chain
          </button>
        )}
        <p className="chain-hint">
          {free
            ? "Free chain: blocks in any order. Click a block to edit it, or its light to switch it on or off. Drag to reorder."
            : `Fixed chain: the eight blocks${wahFixed ? " and the Wah" : ""} in their places. Click a block to edit it, or its light to switch it on or off.`}
          {split && " The Split's rows play side by side: drag blocks into them (not the Gate, Amp or Cab), up to four each."}
        </p>
      </div>
      <div className="chain fw-chain" ref={ref}>
        {lanes.main.map((id) => {
          const wired = col % cols !== 0;
          col = id === "split" ? 0 : col + 1;
          const cls = ["chain-slot", wired && "chain-wired", "chain-movable", drag?.id === id && "chain-dragging"];
          return (
            <Fragment key={id}>
              <div data-main data-id={id} className={cls.filter(Boolean).join(" ")} {...pointer(id)}>
                {tile(id)}
              </div>
              {id === "split" && (
                <div className="fw-split-rows" data-module="split" aria-label="The Split's rows">
                  {([1, 2] as const).map((l) => {
                    const list = lane(lanes, l);
                    return (
                      <div key={l} className="fw-split-row" ref={laneRefs[l - 1]}>
                        <span className="fw-split-label" title={l === 1 ? "Row A (Pan A on the Split)" : "Row B (Pan B on the Split)"}>
                          {l === 1 ? "A" : "B"}
                        </span>
                        {list.map((x, k) => (
                          <div
                            key={x}
                            data-id={x}
                            className={["chain-slot", "fw-split-slot", k > 0 && "chain-wired", "chain-movable", drag?.id === x && "chain-dragging"].filter(Boolean).join(" ")}
                            {...pointer(x)}
                          >
                            {tile(x)}
                          </div>
                        ))}
                        {free && list.length < ROW_MAX && (
                          <div className="fw-split-add">
                            <Picker
                              name={`Add a block to row ${l === 1 ? "A" : "B"}`}
                              small
                              items={addItems(order, true, build)}
                              value={null}
                              text={list.length ? "+" : `+ Add to row ${l === 1 ? "A" : "B"}`}
                              disabled={busy || order.length >= CHAIN_MAX}
                              onPick={(i) => add(ADD_KINDS[i].kind, l)}
                            />
                          </div>
                        )}
                      </div>
                    );
                  })}
                </div>
              )}
            </Fragment>
          );
        })}
        {free && (
          <div className="chain-slot fw-chain-add">
            <Picker
              name="Add Block"
              small
              items={addItems(order, false, build)}
              value={null}
              text={order.length >= CHAIN_MAX ? `Full (${CHAIN_MAX})` : "Add Block"}
              disabled={busy || order.length >= CHAIN_MAX}
              onPick={(i) => add(ADD_KINDS[i].kind)}
            />
          </div>
        )}
      </div>
      {free && order.length === 0 && <p className="fw-note">The chain is empty: the input goes straight to the output. Add a block.</p>}
    </section>
  );
}

function Tile({
  block,
  name,
  on,
  text,
  selected,
  levels,
  dsp,
  onPick,
  onNudge,
  onRemove,
}: {
  block: FwBlock;
  name: string;
  on: boolean;
  text: string;
  selected: boolean;
  /** Build 92: its input and output level (dBFS; null: not reported); undefined: no meters. */
  levels?: [number, number] | null;
  /** Build 185: what it takes of the DSP, in %. */
  dsp?: number;
  onPick: () => void;
  onNudge: (by: number) => void;
  /** A free chain's blocks can be taken out. */
  onRemove?: () => void;
}) {
  const flash = useChangeFlash(block.on, on ? 1 : 0);
  const pick = useRef<HTMLButtonElement>(null);
  return (
    <div
      data-module={block.module}
      title={onRemove ? "Drag, or Alt+← / →, to move it; Delete takes it out" : undefined}
      className={`block ${on ? "block-on" : ""} ${selected ? "block-selected" : ""} ${levels !== undefined ? "block-metered" : ""}`}
      onClick={() => {
        pick.current?.focus(); // (WebKit doesn't focus a clicked button: Alt+← / → and Delete work after a click too)
        onPick();
      }}
    >
      {/* over the whole tile, beside its light and ×: buttons side by side, not inside each other. A click bubbles to the tile */}
      <button
        ref={pick}
        className="block-pick"
        aria-current={selected || undefined}
        aria-label={`${name}: ${text}, ${on ? "on" : "off"}`}
        aria-keyshortcuts={`Alt+ArrowLeft Alt+ArrowRight${onRemove ? " Delete" : ""}`}
        onKeyDown={(e) => {
          if (e.altKey && (e.key === "ArrowLeft" || e.key === "ArrowRight")) {
            e.preventDefault();
            onNudge(e.key === "ArrowLeft" ? -1 : 1);
          } else if (onRemove && e.key === "Delete") onRemove();
        }}
      />
      {flash > 0 && <span key={flash} className="flash" />}
      <span className="block-top">
        <button
          className="block-light"
          onClick={(e) => {
            e.stopPropagation();
            fwSet(block.on, on ? 0 : 1);
          }}
          title={on ? `Switch ${name} off` : `Switch ${name} on`}
          aria-label={on ? `Switch ${name} off` : `Switch ${name} on`}
        />
        <span className="block-name">{name}</span>
        {onRemove && (
          <button
            className="fw-block-remove"
            title={`Take ${name} out of the chain`}
            aria-label={`Remove ${name}`}
            onClick={(e) => {
              e.stopPropagation();
              onRemove();
            }}
          >
            <XIcon size={12} weight="bold" />
          </button>
        )}
      </span>
      <span className="block-foot">
        <span className="block-model">{text}</span>
        {!!dsp && (
          <span className="block-dsp" title={`${name} takes ${blockDspText(dsp)} of the pedal's DSP`}>
            {blockDspText(dsp)}
          </span>
        )}
      </span>
      {levels !== undefined && (
        <span className="fw-tile-meters" title={levels ? `In ${meterText(levels[0])}, out ${meterText(levels[1])}` : undefined}>
          <LevelMeter db={levels?.[0] ?? null} dim={!on} />
          <LevelMeter db={levels?.[1] ?? null} dim={!on} />
        </span>
      )}
    </div>
  );
}

function Detail() {
  const picked = useFwUi((s) => s.block);
  const f = useFwStatus();
  const nam = useFw((s) => s.namSlots);
  const ir = useFw((s) => s.irSlots);
  const usbNam = useFw((s) => s.usbNam);
  const usbIr = useFw((s) => s.usbIr);
  const namLight = useFw((s) => s.namLight);
  const modules = useFw((s) => s.modules);
  const busy = useFw((s) => s.busy != null);
  const has = useHas();
  const build = usePedalBuild();
  const reveal = useReveal<HTMLElement>(picked);
  const outStereo = useFw((s) => (s.settings.out_stereo ?? 0) > 0.5);   // (every hook before the return below: an
                                                                        // empty chain rendered fewer, a blank page)
  // a block out of the chain has no values in the status line: show the first one in it instead
  const order = chainOrder(f);
  const free = isFreeChain(f);
  const id = order.includes(picked) ? picked : order[0];
  if (id == null) return null;
  const block = instBlock(id);
  const name = instNames(order)[id];
  const on = num(f, block.on);
  const dsp = on != null && on > 0.5 ? parseBlockDsp(f.bdsp)?.get(INSTANCES.indexOf(id)) : undefined;
  const t = block.type ? num(f, block.type.key) : 0;
  const type = t == null ? 0 : Math.round(t);
  // v73: the Amp's Engine only when the model has a fitted filter, as the pedal shows it (or while that isn't known
  // here: Bluetooth); else a shortcut to make one
  const isAmp = block.kind === "amp";                    // (build 139: Amp 2 too)
  const modeKey = block.id === "amp2" ? "amp2_mode" : "amp_mode";
  const ampEntry = isAmp ? num(f, SLOT_PICKERS[block.id as "amp" | "amp2"]) : null;
  const ampSlot = ampEntry != null && Math.round(ampEntry) < nam.length && nam[Math.round(ampEntry)] ? Math.round(ampEntry) : null;
  const engine = isAmp && has(modeKey) && ampSlot != null && (namLight.length === 0 || namLight[ampSlot] === true);
  const canFit = isAmp && has(modeKey) && ampSlot != null && namLight[ampSlot] === false;
  // firmware #98 (build 163): Normalize, the model's level (kept by the model, not the preset), and Learn Normalize
  const nzAmp: 1 | 2 = block.id === "amp2" ? 2 : 1;
  const nz = isAmp ? normalizeOf(f, nzAmp) : null;
  const nzParam: FwParam = { ...NORMALIZE, key: `nz${nzAmp}` };
  // build 77: an installed effect module brings its own knobs (fwModules.ts); one not on the pedal, none
  const module = block.type ? installedModule(block, modules, type) : null;
  // build 86: a factory Delay's Sync (the copies': their k6). Own: no Tap note; Tempo, once there is a tempo (status
  // bpm=, 0 before any): the tempo sets the Time, so it is greyed
  const dly = block.kind === "delay" && !isInstalledNum(type);
  const dk = (main: string, slot: number) => (block.id === "delay" ? main : `${block.id}_k${slot}`);
  const own = dly && (num(f, dk("delay_sync", 6)) ?? 0) > 0.5;
  const tempoSets = dly && has("delay_sync") && !own && (num(f, "bpm") ?? 0) > 0;
  const params = typeParams(block, modules, type).filter(
    (p) =>
      has(p.key) &&
      (p.key !== modeKey || engine) &&
      !(dly && p.key === dk("delay_sync", 6) && !has("delay_sync")) &&
      !(own && p.key === dk("delay_note", 5)),
  );
  const missing = block.type != null && t != null && isInstalledNum(type) && module == null;
  const editable = !busy;
  const value = (p: FwParam) => num(f, p.key);
  // build 83: Path (the chain has a Split) and Output (a block that may play stereo, while the output is stereo)
  const extra: FwParam[] = [];
  if (free && order.includes("split") && rowOk(id, build) && has(rowKey(id)) && f[rowKey(id)] != null) extra.push(listParam(rowKey(id), "Path", PATHS));
  if (outStereo && has(monoKey(id)) && f[monoKey(id)] != null && stereoKinds.includes(block.kind) && (block.kind !== "drive" || module != null))
    extra.push(listParam(monoKey(id), "Output", ["Stereo", "Mono"]));

  let title: React.ReactNode;
  if (block.type) {
    const choices = typeChoices(block, modules, t == null ? null : type);
    const items = choices.map((c) => ({ value: c.value, label: c.label, disabled: c.missing }));
    title = (
      <Picker
        name={`${name} type`}
        items={items}
        value={t == null ? null : type}
        text={t == null ? undefined : typeName(block, modules, type)}
        disabled={!editable || t == null}
        onPick={(v) => fwSet(block.type!.key, v)}
      />
    );
  } else if (isSlotBlock(block.id)) {
    // Model, then Variant when the model has more than one (v37: slots named "Model | Variant")
    const key = SLOT_PICKERS[block.id];
    const cur = num(f, key);
    const entry = cur == null ? null : Math.round(cur);
    const loaded = f[SLOT_LOADED[block.id]];
    const slots = isAmp ? nam : ir;
    const usb = (isAmp ? usbNam : usbIr) ?? (slots.length > 0 && entry === slots.length ? (loaded && loaded !== "none" && loaded !== "LOADFAIL" ? loaded.replace(/_/g, " ") : "last upload") : null);
    const list = models(slots, usb);
    const at = entry == null ? null : locate(list, entry);
    const model = at ? list[at[0]] : null;
    title = (
      <div className="fw-model-pick">
        <Picker
          name={isAmp ? `${name} model` : `${name} IR`}
          items={list.map((m, i) => ({ value: i, label: m.variants.length > 1 ? `${m.name}  (${m.variants.length})` : m.name, number: m.variants[0].usb ? "USB" : two(m.variants[0].entry + 1) }))}
          value={at ? at[0] : null}
          text={model ? model.name : slotName(block.id, f, nam, ir)}
          disabled={!editable || list.length === 0}
          onPick={(g) => fwSet(key, switchModel(list, entry, g))}
        />
        {model && model.variants.length > 1 && (
          <div className="fw-variant">
            <span className="fw-eq-preset-label">Variant</span>
            <Picker
              name="Variant"
              small
              items={model.variants.map((v) => ({ value: v.entry, label: v.variant, number: two(v.entry + 1) }))}
              value={entry}
              disabled={!editable}
              onPick={(e) => fwSet(key, e)}
            />
          </div>
        )}
      </div>
    );
  } else if (block.id === "split") {
    // build 83: how many blocks each row holds
    const rows = Object.values(chainRows(f, order));
    const n = (r: number) => rows.filter((x) => x === r).length;
    const blocks = (k: number) => `${k} block${k === 1 ? "" : "s"}`;
    title = <span className="detail-model">{`Row A: ${blocks(n(1))} · Row B: ${blocks(n(2))}`}</span>;
  } else {
    title = <span className="detail-model">{summary(block, f, nam, ir, modules) || name}</span>;
  }

  const loadFailed = isSlotBlock(block.id) && f[SLOT_LOADED[block.id]] === "LOADFAIL";
  const empty = (isAmp && nam.length > 0 && !nam.some(Boolean)) || (block.kind === "cab" && ir.length > 0 && !ir.some(Boolean));

  return (
    <section ref={reveal} className={`detail ${on != null && on < 0.5 ? "detail-off" : ""}`} aria-label={name} data-module={block.module}>
      <header className="detail-head">
        <div className="detail-title">
          <h2 className="detail-module">{name}</h2>
          {title}
        </div>
        <div className="detail-actions">
          {!!dsp && <span className="block-dsp">DSP {blockDspText(dsp)}</span>}
          {block.kind === "eq" && <EqPresetPicker type={type} params={params} values={params.map(value)} disabled={!editable} />}
          <FwSwitch name={name} label={on == null ? "—" : on > 0.5 ? "On" : "Off"} on={on == null ? null : on > 0.5} disabled={!editable} onChange={(v) => fwSet(block.on, v ? 1 : 0)} />
          {free && (
            <button
              className="button button-small button-danger-quiet flush-end"
              disabled={!editable}
              title={`Take ${name} out of this preset's chain (its settings are kept for when it comes back)`}
              onClick={() => fwJob({ type: "chain", order: order.filter((x) => x !== id) })}
            >
              <TrashIcon size={14} /> Remove
            </button>
          )}
        </div>
      </header>
      {module && (
        <p className="fw-note fw-module-note">
          Effect module{module.author ? ` by ${module.author}` : ""}, version {module.ver}
          {isStereo(module) ? " · stereo" : ""} · <span className="fw-mono">{module.id}</span>
        </p>
      )}
      {missing && (
        <p className="fw-note fw-error-text">
          This preset uses an effect module that isn't on the pedal (number {type}): the block lets the sound through unchanged.{" "}
          <button className="link" onClick={() => setFwUi({ tab: "modules" })}>
            Install It
          </button>{" "}
          or pick another type.
        </p>
      )}
      {loadFailed && <p className="fw-note fw-error-text">The pedal couldn't load this {block.id === "amp" ? "model" : "IR"}. Try another slot, or import it again.</p>}
      {empty && (
        <p className="fw-note">
          Nothing saved yet.{" "}
          <button className="link" onClick={() => setFwUi({ tab: "models" })}>
            Import {block.id === "amp" ? "NAM models" : "IRs"}
          </button>
        </p>
      )}
      {block.kind === "eq" && params.length > 0 && (
        <FwEq type={type} params={params} values={params.map(value)} editable={editable} onSet={(k, v) => fwSet(k, v)} />
      )}
      {params.length + extra.length === 0 ? null : (
        <div className="params">
          {[...params, ...extra].map((p) => (
            <FwControl
              key={p.key}
              param={p}
              value={value(p)}
              disabled={!editable || (tempoSets && p.key === dk("delay_ms", 4))}
              onChange={(v) => fwSet(p.key, v)}
            />
          ))}
          {nz && <FwControl param={nzParam} value={nz.value} disabled={!editable} onChange={(v) => fwNormalize(nzAmp, v)} />}
        </div>
      )}
      {nz && (
        <div className="fw-callout">
          <WaveformIcon size={15} aria-hidden />
          <p>
            Normalize is saved to the model, not the preset: every preset that plays it uses it. Learn Normalize sets it while you play for 8 seconds.
          </p>
          <button className="button button-small" disabled={!editable} onClick={() => fwNormalize(nzAmp, nz.learning != null ? "stop" : "learn")}>
            {nz.learning != null ? `Stop Learning (${nz.learning} %)` : "Learn Normalize"}
          </button>
        </div>
      )}
      {canFit && (
        <div className="fw-callout" title="A fitted filter is a lighter version of the model, made on this computer and saved in its slot">
          <InfoIcon size={15} aria-hidden />
          <p>No fitted filter yet. A fitted filter is a lighter copy of this model that sounds close to it and uses about a quarter of the DSP.</p>
          <button className="button button-small" disabled={busy} onClick={() => ampSlot != null && fwJob({ type: "makeLight", slot: ampSlot })}>
            <FunnelSimpleIcon size={14} /> Make Fitted Filter
          </button>
        </div>
      )}
      {block.kind === "split" && (
        <p className="fw-note">
          The Split plays its rows side by side and mixes them here: each row's level and place left to right. With Pedal Settings › Audio › Output on Stereo, A
          hard left and B hard right give one row per side; with Mono the two are mixed. Off, the signal passes by both rows.
        </p>
      )}
      {block.kind === "wah" && (
        <p className="fw-note">
          An expression pedal moves Position (heel 0 %, toe 100 %): any pedal in Pedal Settings › Expression Pedal (on firmware before 1.2.0, the full Dual
          Stomp's slot B). Moving it doesn't mark the preset edited. Or map a MIDI CC to Wah: Position (Pedal Settings › MIDI CCs).
        </p>
      )}
      {block.kind === "delay" && !isInstalledNum(type) && (
        <p className="fw-note">
          {own
            ? "Sync is Own: this delay keeps its Time; taps and MIDI clock leave it."
            : `Tap tempo: set a footswitch to Tap tempo in Pedal Settings › Footswitches › Stomp: left / right (Stomp mode), or turn on MIDI clock in Pedal Settings › MIDI; the delay time follows the tempo × Tap note${
                has("delay_sync") ? ", also when a preset or scene loads (Pedal Settings › MIDI › Delays at a load). Set Sync to Own to keep a time of its own." : "."
              }`}
        </p>
      )}
    </section>
  );
}

/** The EQ's Preset row: applies a curve (all of the type's values); shows the one the values match, or Custom. */
export function EqPresetPicker({
  type,
  params,
  values,
  disabled,
  list = EQ_PRESETS[type] ?? [],
  onApply,
}: {
  type: number;
  params: FwParam[];
  values: (number | null)[];
  disabled: boolean;
  list?: { name: string; values: number[] }[];
  onApply?: (key: string, v: number) => void;
}) {
  const match = matchEqPreset(list, values);
  const items = list.map((p, i) => ({ value: i, label: p.name }));
  const apply = onApply ?? ((k: string, v: number) => fwSet(k, v));
  return (
    <div className="fw-eq-preset" title="The pedal's EQ presets for this type">
      <span className="fw-eq-preset-label">Preset</span>
      <Picker
        name="EQ preset"
        small
        items={items}
        value={match == null ? null : list.findIndex((p) => p.name === match)}
        text={match ?? "Custom"}
        disabled={disabled || values.some((v) => v == null) || type < 0}
        onPick={(i) => list[i].values.forEach((v, j) => params[j] && apply(params[j].key, v))}
      />
    </div>
  );
}

/** Follow the page shown on the pedal's screen, as the official app follows the pedal's block. */
function useFollowPedal() {
  const f = useFwStatus();
  const page = f.ui;
  const last = useRef<string | undefined>(undefined);
  useEffect(() => {
    // "Delay:2", v58 "Delay_2:3" (spaces as _): the names the pedal gives the blocks in the chain
    const name = page?.split(":")[0]?.replace(/_/g, " ");
    if (name && name !== last.current) {
      const names = instNames(chainOrder(f));
      const id = INSTANCES.find((x) => names[x] === name);
      if (id) setFwUi({ block: id });
    }
    last.current = name;
  }, [page]);
}

export default function FwSound() {
  useFollowPedal();
  const known = useFwStatus().preset != null;
  if (!known) return <p className="fw-note">Waiting for the pedal's status…</p>;
  return (
    <div className="editor">
      <StickySave />
      <Current />
      <Chain />
      <Detail />
    </div>
  );
}

