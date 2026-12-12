// Custom firmware: the sound on the pedal. The active preset (save, save as), the chain in its order
// (click to edit, the light to switch on / off, drag to reorder) and the selected block's controls: its type,
// model or IR, and that type's knobs. Values come from the status line, which lists only the selected types'
// knobs, so another type's knobs show once it is selected. Scenes (v42): four sounds in one preset, switched in
// place; edits go to the scene in use and Save stores all four. The looper (v45) under the meters. A free chain
// (v58): up to 12 blocks in any order, copies included, added and removed here.

import { useEffect, useRef, useState } from "react";
import { XIcon } from "@phosphor-icons/react";
import { chainOrder, fwJob, fwSet, isFreeChain, num, setFwUi, useFw, useFwStatus, useFwUi, type FxModule } from "../fw";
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
  nextOfKind,
  PRESET_VALUES,
  SCENES,
  SLOT_PICKERS,
  WAH_BLOCK,
  type KindId,
  type FwBlock,
  type FwParam,
  type InstId,
} from "../fwParams";
import { FwControl, FwPicker, FwSwitch, useChangeFlash } from "./FwControls";
import FwEq from "./FwEq";
import { locate, models, switchModel } from "../fwSlots";
import { installedModule, isInstalledNum, isStereo, typeChoices, typeName, typeParams } from "../fwModules";
import "./Chain.css";
import "./CurrentPreset.css";
import "./Detail.css";
import { ask } from "../dialogs";

const two = (n: number) => String(n).padStart(2, "0");

/** Which keys the firmware has (all, until its help reply is in). */
function useHas() {
  const keys = useFw((s) => s.keys);
  return (key: string) => keys.length === 0 || keys.includes(key);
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

  const level = num(f, "level");
  const input = f.in;
  return (
    <header className="current">
      <div className="current-main">
        <div className="current-meta">
          <span className="current-label">{preset > 0 ? `Preset ${two(preset)}` : "No preset loaded"}</span>
          {edited && (
            <span className="current-unsaved">
              <span className="current-dot" /> Edited
            </span>
          )}
        </div>
        <h1 className="current-name">{name ?? (preset > 0 ? "…" : "Unsaved sound")}</h1>
        <Scenes />
      </div>
      <div className="current-side">
        <div className="current-actions">
          <button
            className="button"
            disabled={busy}
            onClick={() => setFwUi({ dialog: { kind: "save", preset: Math.max(0, preset - 1), name: name ?? "" } })}
          >
            Save As…
          </button>
          <button className={`button ${edited ? "button-primary" : ""}`} disabled={!canSave} title={preset > 0 ? `Save into preset ${two(preset)} (Ctrl+S)` : undefined} onClick={save}>
            Save
          </button>
        </div>
        <div className="fw-meters">
          <Meter label="Level" title="The pedal's master knob (not part of presets; set on the pedal)" frac={level ?? 0} text={level == null ? "—" : `${Math.round(level * 100)}%`} />
          <Meter
            label="Input"
            title="Input peak over the last 0.2 s"
            frac={input && input !== "-inf" ? Math.max(0, (parseFloat(input) + 60) / 60) : 0}
            text={!input ? "—" : input === "-inf" ? "silent" : `${parseFloat(input).toFixed(1)} dB`}
            hot={input != null && parseFloat(input) > -1}
          />
        </div>
        <Looper />
      </div>
    </header>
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
  const mode = num(f, "fs_mode");
  return (
    <div className="fw-scenes">
      <span className="fw-scenes-label">Scene</span>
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
      <span className="fw-scenes-note" title="Scenes 2–4 are saved as the values that differ from scene 1">
        {stored > 0 ? `${stored}${room != null ? ` of ${room}` : ""} values saved in scenes 2–4` : "No scenes saved yet"}
        {mode != null && FOOTSWITCH_MODES[mode] ? ` · Footswitches: ${FOOTSWITCH_MODES[mode]}` : ""}
      </span>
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
    <div className="fw-looper" title="The pedal's looper: one mono loop up to 151 s, one level of undo (Settings › Looper)">
      <div className="fw-meter">
        <span className="fw-meter-label">Looper</span>
        <span className={`fw-meter-bar ${state === "rec" || state === "dub" ? "fw-meter-hot" : ""}`}>
          <span style={{ width: `${len && pos != null && state !== "rec" ? Math.max(0, Math.min(1, pos / len)) * 100 : state === "rec" ? 100 : 0}%` }} />
        </span>
        <span className="fw-meter-value">{LOOP_STATES[state] ?? state}</span>
      </div>
      <div className="fw-looper-row">
        <span className="fw-looper-time">{time}</span>
        <div className="fw-looper-buttons">
          <button className="button button-small" disabled={busy} title="Record / play / overdub (the left looper footswitch)" onClick={() => go("a")}>
            {a}
          </button>
          <button className="button button-small" disabled={busy || state === "empty"} title="Stop / play (the right looper footswitch)" onClick={() => go("b")}>
            {b}
          </button>
          <button
            className="button button-small button-quiet"
            disabled={busy || (!canUndo && !canRedo)}
            title="Undo or redo the last overdub (hold the left looper footswitch)"
            onClick={() => go("undo")}
          >
            {canRedo && !canUndo ? "Redo" : "Undo"}
          </button>
          <button className="button button-small button-quiet" disabled={busy || state === "empty"} title="Clear the loop (hold the right looper footswitch)" onClick={() => go("clear")}>
            Clear
          </button>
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
function summary(b: FwBlock, f: Record<string, string>, nam: (string | null)[], ir: (string | null)[], modules: FxModule[] | null): string {
  if (b.type) {
    const t = num(f, b.type.key);
    return t == null ? "—" : typeName(b, modules, Math.round(t));
  }
  if (b.id === "amp" || b.id === "cab") return slotName(b.id, f, nam, ir);
  if (b.id === "gate") {
    const t = num(f, "gate_thresh");
    return t == null ? "—" : `${Math.round(t)} dB`;
  }
  return "";
}

function slotName(id: "amp" | "cab", f: Record<string, string>, nam: (string | null)[], ir: (string | null)[]) {
  const loaded = f[id === "amp" ? "nam" : "ir"];
  if (loaded === "LOADFAIL") return "Didn't load";
  if (loaded === "none") return "None";
  const i = num(f, SLOT_PICKERS[id]);
  if (i == null) return "—";
  const n = Math.round(i);
  const slots = id === "amp" ? nam : ir;
  // the USB upload's entry is the slot count (50 before v38, 100 from v38)
  if (slots.length > 0 && n === slots.length) return `USB: ${loaded?.replace(/_/g, " ") ?? ""}`;
  return slots[n] ?? loaded?.replace(/_/g, " ") ?? "—";
}

const DRAG_START = 6;
const BLOCK_MIN = 112;
const GAP = 12;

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
    if (off.length && !(await ask(`A free chain starts with the blocks that are on: ${off.join(", ")} will leave it. Make this preset's chain free?`))) return;
  } else {
    const kept = (id: InstId) => BLOCKS.some((b) => b.id === id) || (wahFixed && id === "wah");
    const copies = live.filter((id) => !kept(id)).map((id) => names[id]);
    const out = [...BLOCKS, ...(wahFixed ? [WAH_BLOCK] : [])].filter((b) => !live.includes(b.id)).map((b) => b.name);
    const lost = [copies.length ? `${copies.join(", ")} leave it` : "", out.length ? `${out.join(", ")} come back switched off` : ""].filter(Boolean);
    const has = wahFixed ? "the eight blocks once each, and the Wah" : "the eight blocks once each";
    if (lost.length && !(await ask(`A fixed chain has ${has}: ${lost.join("; ")}. Make this preset's chain fixed?`))) return;
  }
  fwJob({ type: "chainAction", action: toFree ? "free" : "fixed" });
}

/** A free chain's Add list (chain.h add_label): "Delay", "Delay (2 of 3)", "Amp (in the chain)". */
function addItems(order: InstId[]) {
  return ADD_KINDS.map((b, i) => {
    const n = order.filter((x) => kindOf(x) === b.kind).length;
    const m = kindMax(b.kind);
    return { value: i, label: n === 0 ? b.name : m === 1 ? `${b.name} (in the chain)` : `${b.name} (${n} of ${m})`, disabled: n >= m };
  });
}

function Chain() {
  const f = useFwStatus();
  const nam = useFw((s) => s.namSlots);
  const modules = useFw((s) => s.modules);
  const ir = useFw((s) => s.irSlots);
  const busy = useFw((s) => s.busy != null);
  const picked = useFwUi((s) => s.block);
  const has = useHas();
  const live = chainOrder(f);
  // (as Detail: a block out of the chain shows the first one in it)
  const selected = live.includes(picked) ? picked : live[0];
  // v58: a preset's chain is fixed (the eight) or free (absent before v58: always fixed)
  const modes = has("chain_free") && f.chain_free != null;
  const free = isFreeChain(f);
  // v60e: Settings › Chain › Wah in fixed chains (absent before v60e: no Wah)
  const wahFixed = useFw((s) => (s.settings.wah_fixed ?? 0) > 0.5);
  const [drag, setDrag] = useState<{ id: InstId; order: InstId[] } | null>(null);
  const [sent, setSent] = useState<InstId[] | null>(null);
  const press = useRef<{ id: InstId; x: number; y: number } | null>(null);
  const dragged = useRef(false);
  const ref = useRef<HTMLDivElement>(null);
  const [cols, setCols] = useState(99);
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setCols(Math.max(1, Math.floor((el.clientWidth + GAP) / (BLOCK_MIN + GAP)))));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  useEffect(() => setSent(null), [live.join()]);
  useEffect(() => {
    if (!sent) return;
    const t = setTimeout(() => setSent(null), 2000);
    return () => clearTimeout(t);
  }, [sent]);

  const order = drag?.order ?? sent ?? live;
  const names = instNames(order);
  const commit = (next: InstId[]) => {
    if (next.join() === live.join()) return;
    fwJob({ type: "chain", order: next });
    setSent(next);
  };
  // as the pedal's Add (chain.h chain_add): the kind's next block, at the end, switched on
  const add = (kind: KindId) => {
    const id = nextOfKind(kind, order);
    if (!id || order.length >= CHAIN_MAX) return;
    commit([...order, id]);
    fwSet(instBlock(id).on, 1);
    setFwUi({ block: id });
  };
  const remove = (id: InstId) => commit(order.filter((x) => x !== id));
  const slotAt = (x: number, y: number) => {
    let best = 0;
    let dist = Infinity;
    Array.from(ref.current?.children ?? []).forEach((c, i) => {
      const r = c.getBoundingClientRect();
      const d = Math.hypot(x - (r.left + r.width / 2), y - (r.top + r.height / 2));
      if (d < dist) [best, dist] = [i, d];
    });
    return best;
  };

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
        <p className="chain-hint">
          {free
            ? `Click a block to edit it, its light to switch it on or off, × to remove it; drag to change the order (saved with the preset). ${order.length} of ${CHAIN_MAX}: one Gate, Amp, Cab and Wah, up to three OD/FX, EQ, Mod and Delay, two Reverbs.`
            : "Click a block to edit it, its light to switch it on or off. Drag to change the order (saved with the preset)."}
        </p>
        {free && (
          <button
            className="button button-small button-quiet fw-chain-clear"
            disabled={busy || order.length === 0}
            onClick={async () => (await ask("Take every block out of this preset's chain?", "Clear")) && fwJob({ type: "chainAction", action: "clear" })}
          >
            Clear the Chain
          </button>
        )}
      </div>
      <div className="chain fw-chain" ref={ref}>
        {order.map((id, i) => {
          const b = instBlock(id);
          const on = (num(f, b.on) ?? 0) > 0.5;
          const cls = ["chain-slot", i % cols !== 0 && "chain-wired", "chain-movable", drag?.id === id && "chain-dragging"];
          return (
            <div
              key={id}
              className={cls.filter(Boolean).join(" ")}
              onPointerDown={(e) => {
                dragged.current = false;
                if (e.button !== 0 || (e.target as HTMLElement).closest("button")) return;
                press.current = { id, x: e.clientX, y: e.clientY };
              }}
              onPointerMove={(e) => {
                const p = press.current;
                if (!p || (!drag && Math.hypot(e.clientX - p.x, e.clientY - p.y) < DRAG_START)) return;
                if (!drag) {
                  e.currentTarget.setPointerCapture(e.pointerId);
                  window.getSelection()?.removeAllRanges();
                }
                const next = moveTo(order, p.id, slotAt(e.clientX, e.clientY));
                if (!drag || next.join() !== drag.order.join()) setDrag({ id: p.id, order: next });
              }}
              onPointerUp={() => {
                press.current = null;
                if (!drag) return;
                dragged.current = true;
                commit(drag.order);
                setDrag(null);
              }}
              onPointerCancel={() => {
                press.current = null;
                setDrag(null);
              }}
            >
              <Tile
                block={b}
                name={names[id]}
                on={on}
                text={summary(b, f, nam, ir, modules)}
                selected={id === selected}
                onPick={() => {
                  if (dragged.current) dragged.current = false;
                  else setFwUi({ block: id });
                }}
                onNudge={(by) => commit(moveTo(order, id, i + by))}
                onRemove={free && !busy ? () => remove(id) : undefined}
              />
            </div>
          );
        })}
        {free && (
          <div className="chain-slot fw-chain-add">
            <FwPicker
              small
              items={addItems(order)}
              value={null}
              text={order.length >= CHAIN_MAX ? `Full (${CHAIN_MAX})` : "+ Add a block"}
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
  onPick,
  onNudge,
  onRemove,
}: {
  block: FwBlock;
  name: string;
  on: boolean;
  text: string;
  selected: boolean;
  onPick: () => void;
  onNudge: (by: number) => void;
  /** A free chain's blocks can be taken out. */
  onRemove?: () => void;
}) {
  const flash = useChangeFlash(block.on, on ? 1 : 0);
  return (
    <div
      role="button"
      tabIndex={0}
      aria-pressed={selected}
      data-module={block.module}
      aria-label={`${name}: ${text}, ${on ? "on" : "off"}`}
      className={`block ${on ? "block-on" : ""} ${selected ? "block-selected" : ""}`}
      onClick={onPick}
      onKeyDown={(e) => {
        if (e.key === "Enter" || e.key === " ") onPick();
        else if (e.altKey && (e.key === "ArrowLeft" || e.key === "ArrowRight")) {
          e.preventDefault();
          onNudge(e.key === "ArrowLeft" ? -1 : 1);
        } else if (onRemove && e.key === "Delete") onRemove();
      }}
    >
      {flash > 0 && <span key={flash} className="flash" />}
      <span className="block-top">
        <button
          className="block-light"
          onClick={(e) => {
            e.stopPropagation();
            fwSet(block.on, on ? 0 : 1);
          }}
          title={on ? `Switch ${name} off` : `Switch ${name} on`}
          aria-label={on ? "Switch off" : "Switch on"}
        />
        <span className="block-name">{name}</span>
        {onRemove && (
          <button
            className="fw-block-remove"
            title={`Take ${name} out of the chain`}
            aria-label="Remove"
            onClick={(e) => {
              e.stopPropagation();
              onRemove();
            }}
          >
            <XIcon size={12} weight="bold" />
          </button>
        )}
      </span>
      <span className="block-model">{text}</span>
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
  // a block out of the chain has no values in the status line: show the first one in it instead
  const order = chainOrder(f);
  const free = isFreeChain(f);
  const id = order.includes(picked) ? picked : order[0];
  if (id == null) return null;
  const block = instBlock(id);
  const name = instNames(order)[id];
  const on = num(f, block.on);
  const t = block.type ? num(f, block.type.key) : 0;
  const type = t == null ? 0 : Math.round(t);
  // v73: the Amp's Engine only when the model has a fitted filter, as the pedal shows it (or while that isn't known
  // here: Bluetooth); else a shortcut to make one
  const ampEntry = block.id === "amp" ? num(f, SLOT_PICKERS.amp) : null;
  const ampSlot = ampEntry != null && Math.round(ampEntry) < nam.length && nam[Math.round(ampEntry)] ? Math.round(ampEntry) : null;
  const engine = block.id === "amp" && has("amp_mode") && ampSlot != null && (namLight.length === 0 || namLight[ampSlot] === true);
  const canFit = block.id === "amp" && has("amp_mode") && ampSlot != null && namLight[ampSlot] === false;
  // build 77: an installed effect module brings its own knobs (fwModules.ts); one not on the pedal, none
  const params = typeParams(block, modules, type).filter((p) => has(p.key) && (p.key !== "amp_mode" || engine));
  const module = block.type ? installedModule(block, modules, type) : null;
  const missing = block.type != null && t != null && isInstalledNum(type) && module == null;
  const editable = !busy;
  const value = (p: FwParam) => num(f, p.key);

  let title: React.ReactNode;
  if (block.type) {
    const choices = typeChoices(block, modules, t == null ? null : type);
    const items = choices.map((c) => ({ value: c.value, label: c.label, disabled: c.missing }));
    title = (
      <FwPicker
        items={items}
        value={t == null ? null : type}
        text={t == null ? undefined : typeName(block, modules, type)}
        disabled={!editable || t == null}
        onPick={(v) => fwSet(block.type!.key, v)}
      />
    );
  } else if (block.id === "amp" || block.id === "cab") {
    // Model, then Variant when the model has more than one (v37: slots named "Model | Variant")
    const key = SLOT_PICKERS[block.id];
    const cur = num(f, key);
    const entry = cur == null ? null : Math.round(cur);
    const loaded = f[block.id === "amp" ? "nam" : "ir"];
    const slots = block.id === "amp" ? nam : ir;
    const usb = (block.id === "amp" ? usbNam : usbIr) ?? (slots.length > 0 && entry === slots.length ? (loaded && loaded !== "none" && loaded !== "LOADFAIL" ? loaded.replace(/_/g, " ") : "last upload") : null);
    const list = models(slots, usb);
    const at = entry == null ? null : locate(list, entry);
    const model = at ? list[at[0]] : null;
    title = (
      <div className="fw-model-pick">
        <FwPicker
          items={list.map((m, i) => ({ value: i, label: m.variants.length > 1 ? `${m.name}  (${m.variants.length})` : m.name, number: m.variants[0].usb ? "USB" : two(m.variants[0].entry + 1) }))}
          value={at ? at[0] : null}
          text={model ? model.name : slotName(block.id, f, nam, ir)}
          disabled={!editable || list.length === 0}
          onPick={(g) => fwSet(key, switchModel(list, entry, g))}
        />
        {model && model.variants.length > 1 && (
          <div className="fw-variant">
            <span className="fw-eq-preset-label">Variant</span>
            <FwPicker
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
  } else {
    title = <span className="detail-model">{summary(block, f, nam, ir, modules) || name}</span>;
  }

  const loadFailed = (block.id === "amp" && f.nam === "LOADFAIL") || (block.id === "cab" && f.ir === "LOADFAIL");
  const empty = (block.id === "amp" && nam.length > 0 && !nam.some(Boolean)) || (block.id === "cab" && ir.length > 0 && !ir.some(Boolean));

  return (
    <section className={`detail ${on != null && on < 0.5 ? "detail-off" : ""}`} aria-label={name} data-module={block.module}>
      <header className="detail-head">
        <div className="detail-title">
          <span className="detail-module">{name}</span>
          {title}
        </div>
        <div className="detail-actions">
          {block.kind === "eq" && <EqPresetPicker type={type} params={params} values={params.map(value)} disabled={!editable} />}
          <FwSwitch label={on == null ? "—" : on > 0.5 ? "On" : "Off"} on={on == null ? null : on > 0.5} disabled={!editable} onChange={(v) => fwSet(block.on, v ? 1 : 0)} />
          {free && (
            <button
              className="button button-small button-quiet"
              disabled={!editable}
              title={`Take ${name} out of this preset's chain (its settings are kept for when it comes back)`}
              onClick={() => fwJob({ type: "chain", order: order.filter((x) => x !== id) })}
            >
              Remove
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
            Install it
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
      {canFit && (
        <p className="fw-note">
          This model has no fitted filter yet: a lighter version of it, made on this computer, that the Amp can play with about a quarter of the processor.{" "}
          <button className="link" disabled={busy} onClick={() => ampSlot != null && fwJob({ type: "makeLight", slot: ampSlot })}>
            Make Fitted Filter
          </button>
        </p>
      )}
      {block.kind === "eq" && params.length > 0 && (
        <FwEq type={type} params={params} values={params.map(value)} editable={editable} onSet={(k, v) => fwSet(k, v)} />
      )}
      {params.length === 0 ? null : (
        <div className="params">
          {params.map((p) => (
            <FwControl key={p.key} param={p} value={value(p)} disabled={!editable} onChange={(v) => fwSet(p.key, v)} />
          ))}
        </div>
      )}
      {block.kind === "wah" && (
        <p className="fw-note">
          On a full Dual Stomp the expression pedal's slot B moves Position (heel 0 %, toe 100 %) and its button switches the Wah on and off; moving the pedal
          doesn't mark the preset edited. Elsewhere, map a MIDI CC to Wah: Position (Settings › MIDI CCs).
        </p>
      )}
      {block.kind === "delay" && !isInstalledNum(type) && (
        <p className="fw-note">
          Tap tempo: set a footswitch to Tap tempo in Settings › Footswitches › Stomp: left / right (Stomp mode), or turn on MIDI clock in Settings ›
          MIDI; the delay time follows the tempo × Tap note.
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
      <FwPicker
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
      <Current />
      <Chain />
      <Detail />
    </div>
  );
}

