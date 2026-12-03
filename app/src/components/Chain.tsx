import { FlowArrowIcon, PowerIcon } from "@phosphor-icons/react";
import { useEffect, useRef, useState } from "react";
import { flashKey, send, useStore } from "../store";
import type { Block } from "../types";
import "./Chain.css";

interface Props {
  shown: number;
  pinned: number | null;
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
  const toggle = (e: React.MouseEvent) => {
    e.stopPropagation();
    send({ type: "setHead", module: block.module, model: block.model, on: !block.on });
  };
  return (
    <div
      role="button"
      tabIndex={0}
      data-module={block.key}
      className={`block ${block.on ? "block-on" : ""} ${selected ? "block-selected" : ""}`}
      onClick={onPick}
      onKeyDown={(e) => {
        if (e.key === "Enter" || e.key === " ") onPick();
        else if (onNudge && e.altKey && (e.key === "ArrowLeft" || e.key === "ArrowRight")) {
          e.preventDefault();
          onNudge(e.key === "ArrowLeft" ? -1 : 1);
        }
      }}
    >
      {flash > 0 && <span key={flash} className="glow" />}
      {block.effect && canToggle ? (
        <button className="block-led block-led-button" onClick={toggle} title={block.on ? "Bypass" : "Switch on"}>
          <PowerIcon size={11} weight="bold" />
        </button>
      ) : (
        <span className="block-led" />
      )}
      <span className="block-title">{block.title}</span>
      <span className="block-summary">{block.summary}</span>
    </div>
  );
}

const BLOCK_MIN = 96; // keep in step with Chain.css
const GAP = 14;
/** The first eight entries are the effect blocks the pedal can reorder; looper and drum stay last. */
const EFFECTS = 8;
/** How far the pointer moves before a press becomes a drag. */
const DRAG_START = 6;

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
    const ro = new ResizeObserver(() => setCols(Math.max(1, Math.floor((el.clientWidth + GAP) / (BLOCK_MIN + GAP)))));
    ro.observe(el);
    return () => ro.disconnect();
  }, [ready]);
  return [ref, cols] as const;
}

export default function Chain({ shown, pinned, onPick }: Props) {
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

  const effects = drag?.order ?? sent ?? live.chain.slice(0, EFFECTS);
  const order = [...effects, ...live.chain.slice(EFFECTS)];
  // the looper and drum sit after the chain, not in it
  const wired = (i: number) => i % cols !== 0 && i < EFFECTS;

  const commit = (next: number[]) => {
    if (next.join() === live.chain.slice(0, EFFECTS).join()) return;
    send({ type: "setChain", order: next });
    setSent(next);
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
    if (!canEdit || e.button !== 0 || (e.target as HTMLElement).closest("button")) return;
    press.current = { module: m, x: e.clientX, y: e.clientY };
    e.currentTarget.setPointerCapture(e.pointerId);
  };
  const onPointerMove = (e: React.PointerEvent) => {
    const p = press.current;
    if (!p || (!drag && Math.hypot(e.clientX - p.x, e.clientY - p.y) < DRAG_START)) return;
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
    <section className="card">
      <h2 className="card-title">
        <FlowArrowIcon size={15} /> Signal chain
        {pinned != null && <span className="chip">Pinned · click again to follow the pedal</span>}
        {canEdit && <span className="chain-hint">Drag blocks to reorder</span>}
      </h2>
      <div className="chain" ref={ref}>
        {order.map((m, i) => {
          const movable = canEdit && i < EFFECTS;
          const cls = ["chain-slot", wired(i) && "chain-wired", movable && "chain-movable", drag?.module === m && "chain-dragging"];
          return (
            <div
              key={m}
              className={cls.filter(Boolean).join(" ")}
              onPointerDown={movable ? onPointerDown(m) : undefined}
              onPointerMove={movable ? onPointerMove : undefined}
              onPointerUp={movable ? onPointerUp : undefined}
              onPointerCancel={movable ? onPointerCancel : undefined}
            >
              <ChainBlock
                block={live.blocks[m]}
                selected={m === shown}
                canToggle={canEdit}
                onPick={() => {
                  if (dragged.current) dragged.current = false;
                  else onPick(m);
                }}
                onNudge={movable ? (by) => commit(moveTo(effects, m, i + by)) : undefined}
              />
            </div>
          );
        })}
      </div>
    </section>
  );
}
