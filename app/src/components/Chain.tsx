import { useEffect, useRef, useState } from "react";
import { announce } from "../announce";
import { DRAG_START } from "../controls";
import { flashKey, send, useStore } from "../store";
import { MODULE_NAMES } from "../text";
import type { Block } from "../types";
import "./Chain.css";

interface Props {
  selected: number;
  onPick: (module: number) => void;
}

interface BlockProps {
  block: Block;
  selected: boolean;
  canToggle: boolean;
  onPick: () => void;
  /** Alt+←/→ moves the block one place along the chain. */
  onNudge?: (by: number) => void;
}

function ChainBlock({ block, selected, canToggle, onPick, onNudge }: BlockProps) {
  const flash = useStore((s) => s.flashes[flashKey(block.module)] ?? 0);
  const name = MODULE_NAMES[block.key];
  const pick = useRef<HTMLButtonElement>(null);
  const toggle = (e: React.MouseEvent) => {
    e.stopPropagation();
    send({ type: "setHead", module: block.module, model: block.model, on: !block.on });
  };
  return (
    <div
      data-module={block.key}
      title={onNudge ? "Drag, or Alt+← / →, to move it" : undefined}
      className={`block ${block.on ? "block-on" : ""} ${selected ? "block-selected" : ""}`}
      onClick={() => {
        pick.current?.focus(); // (WebKit doesn't focus a clicked button: Alt+← / → work after a click too)
        onPick();
      }}
    >
      {/* over the whole tile, beside its light: two buttons, not one inside the other. A click bubbles to the tile */}
      <button
        ref={pick}
        className="block-pick"
        aria-current={selected || undefined}
        aria-label={`${name}: ${block.summary}, ${block.on ? "on" : "off"}`}
        aria-keyshortcuts={onNudge ? "Alt+ArrowLeft Alt+ArrowRight" : undefined}
        onKeyDown={(e) => {
          if (!onNudge || !e.altKey || (e.key !== "ArrowLeft" && e.key !== "ArrowRight")) return;
          e.preventDefault();
          onNudge(e.key === "ArrowLeft" ? -1 : 1);
        }}
      />
      {flash > 0 && <span key={flash} className="flash" />}
      <span className="block-top">
        {canToggle ? (
          <button className="block-light" onClick={toggle} title={block.on ? `Switch ${name} off` : `Switch ${name} on`} aria-label={block.on ? `Switch ${name} off` : `Switch ${name} on`} />
        ) : (
          <span className="block-light" />
        )}
        <span className="block-name">{name}</span>
      </span>
      <span className="block-model">{block.summary}</span>
    </div>
  );
}

/** The first eight entries are the effect blocks the pedal can reorder; looper and drum stay last. */
const EFFECTS = 8;

function moveTo(order: number[], module: number, to: number) {
  const out = order.filter((m) => m !== module);
  out.splice(Math.max(0, Math.min(to, out.length)), 0, module);
  return out;
}

/** How many blocks fit on one row of the chain grid, so wires don't cross a line break. */
function useColumns(ready: boolean) {
  const ref = useRef<HTMLDivElement>(null);
  const [cols, setCols] = useState(99);
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    // the grid's own column count (auto-fit), so a row's first block is never wired to the row above
    const ro = new ResizeObserver(() => setCols(Math.max(1, getComputedStyle(el).gridTemplateColumns.split(" ").filter(Boolean).length)));
    ro.observe(el);
    return () => ro.disconnect();
  }, [ready]);
  return [ref, cols] as const;
}

export default function Chain({ selected, onPick }: Props) {
  const live = useStore((s) => s.sections.live);
  const canEdit = useStore((s) => s.sections.conn?.canEditSound ?? false);
  const [ref, cols] = useColumns(live != null);
  // the order while a block is dragged, then the order sent until the pedal's state shows it
  const [drag, setDrag] = useState<{ module: number; order: number[] } | null>(null);
  const [sent, setSent] = useState<number[] | null>(null);
  const press = useRef<{ module: number; x: number; y: number } | null>(null);
  const dragged = useRef(false);
  const liveOrder = live?.chain.join();
  useEffect(() => setSent(null), [liveOrder]);
  useEffect(() => {
    if (!sent) return;
    const t = setTimeout(() => setSent(null), 2000);
    return () => clearTimeout(t);
  }, [sent]);
  if (!live) return null;

  // the looper and drums have their own page
  const effects = drag?.order ?? sent ?? live.chain.slice(0, EFFECTS);
  // no wire into the first block of a row
  const wired = (i: number) => i % cols !== 0;

  const commit = (next: number[]) => {
    if (next.join() === live.chain.slice(0, EFFECTS).join()) return;
    send({ type: "setChain", order: next });
    setSent(next);
  };

  /** Alt+← / →: one place along, and where it is now for screen readers (at an end it stays, and that is said too). */
  const nudge = (module: number, by: number) => {
    const next = moveTo(effects, module, effects.indexOf(module) + by);
    commit(next);
    announce(`${MODULE_NAMES[live.blocks[module].key]}, position ${next.indexOf(module) + 1} of ${next.length}`);
  };

  /** The effect slot nearest the pointer (grid cells keep their place while blocks move). */
  const slotAt = (x: number, y: number) => {
    const cells = Array.from(ref.current?.children ?? []).slice(0, EFFECTS);
    let best = 0;
    let bestDist = Infinity;
    cells.forEach((c, i) => {
      const r = c.getBoundingClientRect();
      const d = Math.hypot(x - (r.left + r.width / 2), y - (r.top + r.height / 2));
      if (d < bestDist) [best, bestDist] = [i, d];
    });
    return best;
  };

  const onPointerDown = (m: number) => (e: React.PointerEvent<HTMLDivElement>) => {
    dragged.current = false;
    if (!canEdit || e.button !== 0 || (e.target as HTMLElement).closest(".block-light")) return;
    press.current = { module: m, x: e.clientX, y: e.clientY };
  };
  const onPointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    const p = press.current;
    if (!p || (!drag && Math.hypot(e.clientX - p.x, e.clientY - p.y) < DRAG_START)) return;
    // only now: capturing at the press would send the click to the slot instead of the block
    if (!drag) {
      e.currentTarget.setPointerCapture(e.pointerId);
      window.getSelection()?.removeAllRanges();
    }
    const next = moveTo(effects, p.module, slotAt(e.clientX, e.clientY));
    if (!drag || next.join() !== drag.order.join()) setDrag({ module: p.module, order: next });
  };
  const onPointerUp = () => {
    press.current = null;
    if (!drag) return; // a plain click, handled by the block
    dragged.current = true; // swallow the click that ends the drag
    commit(drag.order);
    setDrag(null);
  };
  const onPointerCancel = () => {
    press.current = null;
    setDrag(null);
  };

  return (
    <section className="chain-section" aria-label="Signal chain">
      <div className="chain-head">
        <h2 className="section-title">Signal Chain</h2>
        <p className="chain-hint">
          {canEdit ? "Click a block to edit it, or its light to switch it on or off. Drag to change the order." : "Click a block to see its settings."}
        </p>
      </div>
      <div className="chain" ref={ref}>
        {effects.map((m, i) => {
          const cls = ["chain-slot", wired(i) && "chain-wired", canEdit && "chain-movable", drag?.module === m && "chain-dragging"];
          return (
            <div
              key={m}
              className={cls.filter(Boolean).join(" ")}
              onPointerDown={canEdit ? onPointerDown(m) : undefined}
              onPointerMove={canEdit ? onPointerMove : undefined}
              onPointerUp={canEdit ? onPointerUp : undefined}
              onPointerCancel={canEdit ? onPointerCancel : undefined}
            >
              <ChainBlock
                block={live.blocks[m]}
                selected={m === selected}
                canToggle={canEdit}
                onPick={() => {
                  if (dragged.current) dragged.current = false;
                  else onPick(m);
                }}
                onNudge={canEdit ? (by) => nudge(m, by) : undefined}
              />
            </div>
          );
        })}
      </div>
    </section>
  );
}
