// Custom firmware (private): the sound on the pedal. The active preset (save, save as), the chain in its order
// (click to edit, the light to switch on / off, drag to reorder) and the selected block's controls: its type,
// model or IR, and that type's knobs. Values come from the status line, which lists only the selected types'
// knobs, so another type's knobs show once it is selected.

import { useEffect, useRef, useState } from "react";
import { chainOrder, fwJob, fwSet, num, setFwUi, useFw, useFwStatus, useFwUi } from "../fw";
import { BLOCKS, EQ_PRESETS, matchEqPreset, SLOT_PICKERS, type BlockId, type FwBlock, type FwParam } from "../fwParams";
import { FwControl, FwPicker, FwSwitch, useChangeFlash } from "./FwControls";
import FwEq from "./FwEq";
import { locate, models, switchModel } from "../fwSlots";
import "./Chain.css";
import "./CurrentPreset.css";
import "./Detail.css";

const byId = (id: BlockId) => BLOCKS.find((b) => b.id === id)!;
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
      </div>
    </header>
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

/** What a block's tile says: its type, model or IR, or its main setting. */
function summary(b: FwBlock, f: Record<string, string>, nam: (string | null)[], ir: (string | null)[]): string {
  if (b.type) {
    const t = num(f, b.type.key);
    return t == null ? "—" : (b.type.labels?.[Math.round(t)] ?? "?");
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

function moveTo(order: BlockId[], id: BlockId, to: number) {
  const out = order.filter((m) => m !== id);
  out.splice(Math.max(0, Math.min(to, out.length)), 0, id);
  return out;
}

function Chain() {
  const f = useFwStatus();
  const nam = useFw((s) => s.namSlots);
  const ir = useFw((s) => s.irSlots);
  const selected = useFwUi((s) => s.block);
  const live = chainOrder(f);
  const [drag, setDrag] = useState<{ id: BlockId; order: BlockId[] } | null>(null);
  const [sent, setSent] = useState<BlockId[] | null>(null);
  const press = useRef<{ id: BlockId; x: number; y: number } | null>(null);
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
  const commit = (next: BlockId[]) => {
    if (next.join() === live.join()) return;
    fwJob({ type: "chain", order: next });
    setSent(next);
  };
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
        <p className="chain-hint">Click a block to edit it, its light to switch it on or off. Drag to change the order (saved with the preset).</p>
      </div>
      <div className="chain" ref={ref}>
        {order.map((id, i) => {
          const b = byId(id);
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
                on={on}
                text={summary(b, f, nam, ir)}
                selected={id === selected}
                onPick={() => {
                  if (dragged.current) dragged.current = false;
                  else setFwUi({ block: id });
                }}
                onNudge={(by) => commit(moveTo(order, id, i + by))}
              />
            </div>
          );
        })}
      </div>
    </section>
  );
}

function Tile({ block, on, text, selected, onPick, onNudge }: { block: FwBlock; on: boolean; text: string; selected: boolean; onPick: () => void; onNudge: (by: number) => void }) {
  const flash = useChangeFlash(block.on, on ? 1 : 0);
  return (
    <div
      role="button"
      tabIndex={0}
      aria-pressed={selected}
      data-module={block.module}
      aria-label={`${block.name}: ${text}, ${on ? "on" : "off"}`}
      className={`block ${on ? "block-on" : ""} ${selected ? "block-selected" : ""}`}
      onClick={onPick}
      onKeyDown={(e) => {
        if (e.key === "Enter" || e.key === " ") onPick();
        else if (e.altKey && (e.key === "ArrowLeft" || e.key === "ArrowRight")) {
          e.preventDefault();
          onNudge(e.key === "ArrowLeft" ? -1 : 1);
        }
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
          title={on ? `Switch ${block.name} off` : `Switch ${block.name} on`}
          aria-label={on ? "Switch off" : "Switch on"}
        />
        <span className="block-name">{block.name}</span>
      </span>
      <span className="block-model">{text}</span>
    </div>
  );
}

function Detail() {
  const id = useFwUi((s) => s.block);
  const block = byId(id);
  const f = useFwStatus();
  const nam = useFw((s) => s.namSlots);
  const ir = useFw((s) => s.irSlots);
  const usbNam = useFw((s) => s.usbNam);
  const usbIr = useFw((s) => s.usbIr);
  const busy = useFw((s) => s.busy != null);
  const has = useHas();
  const on = num(f, block.on);
  const t = block.type ? num(f, block.type.key) : 0;
  const type = t == null ? 0 : Math.round(t);
  const params = block.params(type).filter((p) => has(p.key));
  const editable = !busy;
  const value = (p: FwParam) => num(f, p.key);

  let title: React.ReactNode;
  if (block.type) {
    const items = (block.type.labels ?? []).map((label, i) => ({ value: i, label }));
    title = <FwPicker items={items} value={t == null ? null : type} disabled={!editable || t == null} onPick={(v) => fwSet(block.type!.key, v)} />;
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
    title = <span className="detail-model">{summary(block, f, nam, ir) || block.name}</span>;
  }

  const loadFailed = (block.id === "amp" && f.nam === "LOADFAIL") || (block.id === "cab" && f.ir === "LOADFAIL");
  const empty = (block.id === "amp" && nam.length > 0 && !nam.some(Boolean)) || (block.id === "cab" && ir.length > 0 && !ir.some(Boolean));

  return (
    <section className={`detail ${on != null && on < 0.5 ? "detail-off" : ""}`} aria-label={block.name} data-module={block.module}>
      <header className="detail-head">
        <div className="detail-title">
          <span className="detail-module">{block.name}</span>
          {title}
        </div>
        <div className="detail-actions">
          {block.id === "eq" && <EqPresetPicker type={type} params={params} values={params.map(value)} disabled={!editable} />}
          <FwSwitch label={on == null ? "—" : on > 0.5 ? "On" : "Off"} on={on == null ? null : on > 0.5} disabled={!editable} onChange={(v) => fwSet(block.on, v ? 1 : 0)} />
        </div>
      </header>
      {loadFailed && <p className="fw-note fw-error-text">The pedal couldn't load this {block.id === "amp" ? "model" : "IR"}. Try another slot, or import it again.</p>}
      {empty && (
        <p className="fw-note">
          Nothing saved yet.{" "}
          <button className="link" onClick={() => setFwUi({ tab: "models" })}>
            Import {block.id === "amp" ? "NAM models" : "IRs"}
          </button>
        </p>
      )}
      {block.id === "eq" && params.length > 0 && (
        <FwEq type={type} params={params} values={params.map(value)} editable={editable} onSet={(k, v) => fwSet(k, v)} />
      )}
      {params.length === 0 ? null : (
        <div className="params">
          {params.map((p) => (
            <FwControl key={p.key} param={p} value={value(p)} disabled={!editable} onChange={(v) => fwSet(p.key, v)} />
          ))}
        </div>
      )}
      {block.id === "delay" && (
        <p className="fw-note">Tap tempo: set a footswitch to Tap tempo in Settings › Footswitches; the delay time follows the taps × Tap note.</p>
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
  const page = useFwStatus().ui;
  const last = useRef<string | undefined>(undefined);
  useEffect(() => {
    const name = page?.split(":")[0];
    if (name && name !== last.current) {
      const b = BLOCKS.find((x) => x.name === name);
      if (b) setFwUi({ block: b.id });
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

