import { ArrowsDownUpIcon, DotsThreeIcon, FloppyDiskIcon, MagnifyingGlassIcon, TrayArrowDownIcon, TrayArrowUpIcon } from "@phosphor-icons/react";
import { useEffect, useRef, useState } from "react";
import { useAnnounceFound } from "../announce";
import { useRowFocus } from "../focus";
import { DRAG_START } from "../controls";
import { send, useEditable, useStore } from "../store";
import type { PresetItem } from "../types";
import { openDialog } from "../ui";
import Progress from "./Progress";
import Menu from "./Menu";
import "./PresetList.css";

/** "5", "p5", "P05" and "05" find P05; anything else searches the names. */
function matches(label: string, name: string | null, query: string) {
  const q = query.trim().toLowerCase();
  if (!q) return true;
  const num = q.replace(/^p/, "");
  if (/^\d+$/.test(num)) return Number(num) === Number(label.slice(1));
  return (name ?? "").toLowerCase().includes(q);
}

/** Within this distance of the list's top or bottom, a drag scrolls it. */
const EDGE = 40;

/** Drag presets to reorder them: the dragged one goes to the slot it's dropped on, the rest shift. */
function useReorder(enabled: boolean, list: React.RefObject<HTMLOListElement | null>, onDrop: (from: number, to: number) => void) {
  const press = useRef<{ from: number; x: number; y: number } | null>(null);
  const [drag, setDrag] = useState<{ from: number; over: number; x: number; y: number } | null>(null);
  const dragged = useRef(false);
  const pointerY = useRef(0);

  // scroll the list while the pointer is held near its top or bottom
  useEffect(() => {
    if (!drag) return;
    const t = setInterval(() => {
      const el = list.current;
      if (!el) return;
      const r = el.getBoundingClientRect();
      if (pointerY.current < r.top + EDGE) el.scrollTop -= 12;
      else if (pointerY.current > r.bottom - EDGE) el.scrollTop += 12;
    }, 16);
    return () => clearInterval(t);
  }, [drag != null]);

  const rowAt = (x: number, y: number) => {
    const row = document.elementFromPoint(x, y)?.closest<HTMLElement>(".preset-row[data-index]");
    return row ? Number(row.dataset.index) : null;
  };

  return {
    drag,
    /** True once, right after a drag ends, so the click that ends it is ignored. */
    consumeClick: () => {
      const d = dragged.current;
      dragged.current = false;
      return d;
    },
    handlers: (index: number) =>
      enabled
        ? {
            onPointerDown: (e: React.PointerEvent<HTMLElement>) => {
              dragged.current = false;
              if (e.button !== 0) return;
              press.current = { from: index, x: e.clientX, y: e.clientY };
            },
            onPointerMove: (e: React.PointerEvent<HTMLElement>) => {
              const p = press.current;
              pointerY.current = e.clientY;
              if (!p || (!drag && Math.hypot(e.clientX - p.x, e.clientY - p.y) < DRAG_START)) return;
              if (!drag) {
                e.currentTarget.setPointerCapture(e.pointerId);
                window.getSelection()?.removeAllRanges();
              }
              const over = rowAt(e.clientX, e.clientY) ?? drag?.over ?? p.from;
              setDrag({ from: p.from, over, x: e.clientX, y: e.clientY });
            },
            onPointerUp: () => {
              press.current = null;
              if (!drag) return;
              dragged.current = true;
              setDrag(null);
              if (drag.over !== drag.from) onDrop(drag.from, drag.over);
            },
            onPointerCancel: () => {
              press.current = null;
              setDrag(null);
            },
          }
        : {},
  };
}

/** While presets are being moved on the pedal, then what happened, for a few seconds. */
function MoveStatus({ moving, onDone }: { moving: boolean; onDone: () => void }) {
  const restore = useStore((s) => s.sections.restore);
  const job = restore?.job;
  const outcome = restore?.outcome;
  useEffect(() => {
    if (!moving || job || !outcome) return;
    const t = setTimeout(() => {
      send({ type: "clearRestoreOutcome" });
      onDone();
    }, 5000);
    return () => clearTimeout(t);
  }, [moving, job, outcome]);
  if (!moving || (!job && !outcome)) return null;
  return (
    <div className={`move-status ${outcome?.error ? "move-status-error" : ""}`}>
      {job ? (
        <>
          <span>{job.text}</span>
          <Progress className="move-bar" label={job.text} done={job.done} total={job.total} />
        </>
      ) : (
        <span>{outcome?.text}</span>
      )}
    </div>
  );
}

export default function PresetList() {
  const presets = useStore((s) => s.sections.presets);
  const editable = useEditable();
  const canSave = useStore((s) => s.sections.conn?.canEditSound ?? false);
  const liveName = useStore((s) => s.sections.live?.name ?? "");
  const busy = useStore((s) => s.sections.restore?.job != null || s.sections.import?.job != null);
  const [query, setQuery] = useState("");
  const [menu, setMenu] = useState<{ preset: PresetItem; x: number; y: number } | null>(null);
  const [moving, setMoving] = useState(false);
  const currentRef = useRef<HTMLButtonElement>(null);
  const search = useRef<HTMLInputElement>(null);
  const current = presets?.current ?? null;
  const items = presets?.items.filter((p) => matches(p.label, p.name, query)) ?? [];
  useAnnounceFound(presets ? query : "", items.length, "preset");
  const { list, tab, handlers: rowKeys } = useRowFocus(items.map((p) => p.index), current);
  const allRead = presets?.items.every((p) => p.name != null) ?? false;

  const move = (from: number, to: number) => {
    const touchesActive = current != null && current >= Math.min(from, to) && current <= Math.max(from, to);
    // unsaved changes would be lost when the active preset is reloaded: ask first
    if (presets?.modified && touchesActive) openDialog({ kind: "move", from, to });
    else {
      send({ type: "movePreset", from, to });
      setMoving(true);
    }
  };
  // dragging reorders the whole list, so not while it's filtered
  const reorder = useReorder(editable && allRead && !busy && !query.trim(), list, move);

  // Ctrl+F (⌘F) searches the presets
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "f") {
        e.preventDefault();
        search.current?.focus();
        search.current?.select();
      }
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, []);

  // keep the active preset in view when it changes on the pedal
  useEffect(() => {
    currentRef.current?.scrollIntoView({ block: "nearest", behavior: "smooth" });
  }, [current]);

  // a move started from the Move dialog shows its progress here too
  const restoreText = useStore((s) => s.sections.restore?.job?.text);
  useEffect(() => {
    if (restoreText?.startsWith("Moving")) setMoving(true);
  }, [restoreText]);

  const drag = reorder.drag;

  const menuItems = (p: PresetItem) => [
    {
      label: "Save Current Sound Here…",
      icon: <FloppyDiskIcon size={15} />,
      disabled: !canSave,
      hint: "Connect to the pedal to save",
      onSelect: () => openDialog({ kind: "save", slot: p.index, name: liveName || (p.name ?? "") }),
    },
    {
      label: "Move To…",
      icon: <ArrowsDownUpIcon size={15} />,
      disabled: !editable || !allRead || busy,
      hint: "Connect to the pedal and wait until it has been read",
      onSelect: () => openDialog({ kind: "move", from: p.index, to: p.index }),
    },
    {
      label: "Export to File…",
      icon: <TrayArrowUpIcon size={15} />,
      disabled: p.name == null,
      hint: "Wait for the pedal to be read",
      onSelect: () => openDialog({ kind: "export", preset: p.index }),
    },
  ];

  return (
    <aside className="presets" aria-label="Presets">
      <div className="presets-head">
        <h2 className="presets-title">Presets</h2>
        <label className="preset-search">
          <MagnifyingGlassIcon size={15} />
          <input
            ref={search}
            placeholder="Search presets"
            aria-label="Search presets"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Escape") setQuery("");
              if (e.key === "Enter" && items[0] && editable && items[0].index !== current) {
                send({ type: "selectPreset", index: items[0].index });
              }
            }}
          />
        </label>
      </div>
      <ol className={`preset-items ${drag ? "preset-items-dragging" : ""}`} ref={list} aria-label="Presets" {...rowKeys}>
        {items.map((p) => {
          const active = p.index === current;
          const drop = drag && drag.over === p.index && drag.over !== drag.from ? "preset-drop" : "";
          return (
            <li
              key={p.index}
              data-index={p.index}
              className={`preset-row ${active ? "preset-active" : ""} ${p.name ? "" : "preset-row-empty"} ${drag?.from === p.index ? "preset-dragged" : ""} ${drop}`}
              onContextMenu={(e) => {
                e.preventDefault();
                setMenu({ preset: p, x: e.clientX, y: e.clientY });
              }}
            >
              <button
                ref={active ? currentRef : undefined}
                className="preset"
                tabIndex={tab(p.index)}
                aria-current={active || undefined}
                disabled={!editable}
                onClick={() => !reorder.consumeClick() && !active && send({ type: "selectPreset", index: p.index })}
                {...reorder.handlers(p.index)}
              >
                <span className="preset-label">{p.label}</span>
                <span className={`preset-name ${p.name ? "" : "faint"}`}>{p.name || "—"}</span>
                {active && presets?.modified && <span className="preset-modified" role="img" aria-label="Unsaved changes" title="Unsaved changes" />}
              </button>
              <button
                className="preset-more"
                tabIndex={tab(p.index)}
                title="More"
                aria-label={`More for ${p.label}`}
                onClick={(e) => {
                  const r = e.currentTarget.getBoundingClientRect();
                  setMenu({ preset: p, x: r.left, y: r.bottom + 4 });
                }}
              >
                <DotsThreeIcon size={18} weight="bold" />
              </button>
            </li>
          );
        })}
        {presets && items.length === 0 && <li className="preset-none">No preset matches “{query.trim()}”</li>}
      </ol>
      {drag && presets && (
        <div className="preset-ghost" style={{ left: drag.x + 14, top: drag.y + 10 }}>
          {presets.items[drag.from]?.name} → {presets.items[drag.over]?.label}
        </div>
      )}
      <MoveStatus moving={moving} onDone={() => setMoving(false)} />
      <div className="preset-tools">
        <button className="button button-small" onClick={() => openDialog({ kind: "restore" })} title="Put presets from a file on the pedal">
          <TrayArrowDownIcon size={15} /> Import…
        </button>
        <button className="button button-small" onClick={() => openDialog({ kind: "export", preset: null })} title="Save presets, or a backup of the whole pedal, to a file">
          <TrayArrowUpIcon size={15} /> Export All…
        </button>
      </div>
      {menu && <Menu x={menu.x} y={menu.y} items={menuItems(menu.preset)} onClose={() => setMenu(null)} />}
    </aside>
  );
}
