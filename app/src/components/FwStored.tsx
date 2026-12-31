// Pedal Settings › Storage › Effects and Shells: every installed effect and shell where it is, by name and to scale, and the
// space between them (shared storage, firmware build 194).

import { useMemo, useState, type CSSProperties, type ReactNode } from "react";
import type { FwPool, FwShells, FxModule } from "../fw";
import { BLOCKS } from "../fwParams";
import { kindBlock, kindName } from "../fwModules";
import { inStorage, poolFree, roomFor, size, type StoredItem } from "../fwStorage";
import { usePhone } from "./SideContent";

type Sort = "size" | "name" | "type";
const SORTS: { id: Sort; name: string }[] = [
  { id: "size", name: "Size" },
  { id: "name", name: "Name" },
  { id: "type", name: "Type" },
];
/** This many whole rows free, one after another, are said in one line. */
const LONG = 3;

const typeOf = (x: StoredItem) => (x.kind == null ? "Shell" : kindName(x.kind));
const moduleOf = (x: StoredItem) => BLOCKS.find((b) => x.kind != null && b.id === kindBlock(x.kind))?.module;

/** One row of the drawing, or several that are free. */
interface Part {
  from: number;
  n: number;
  item: StoredItem | null;
  kept: boolean;
  start: boolean;
}
type Row = { free: number } | { parts: Part[] };

function rows(pool: FwPool, items: StoredItem[], cols: number): Row[] {
  const by = new Map<number, StoredItem>();
  for (const x of items) for (let i = 0; i < x.n; i++) by.set(x.at + i, x);
  const out: Row[] = [];
  for (let at = 0; at < pool.map.length; at += cols) {
    const parts: Part[] = [];
    const end = Math.min(at + cols, pool.map.length);
    for (let s = at; s < end; s++) {
      const item = by.get(s) ?? null, kept = pool.map[s] === "r", last = parts[parts.length - 1];
      if (last && last.item === item && last.kept === kept) last.n++;
      else parts.push({ from: s - at, n: 1, item, kept, start: !item || item.at === s });
    }
    const all = parts.length === 1 && !parts[0].item && !parts[0].kept;
    const last = out[out.length - 1];
    if (all && last && "free" in last) last.free++;
    else out.push(all ? { free: 1 } : { parts });
  }
  return out;
}

/** How much is free, in words. */
export function roomText(pool: FwPool, modules: FxModule[]) {
  const effects = modules.filter((m) => m.where === "installed");
  const usual = effects.length ? Math.round(effects.reduce((n, m) => n + m.size, 0) / effects.length) : 9000;
  const more = Math.max(0, Math.min(roomFor(pool, usual), 256 - effects.length));
  return { more, usual, own: effects.length > 0 };
}

/** `children`: between the drawing and the list; with them the first line is left out (the popup says it itself). */
export default function FwStored({ pool, modules, shells, children }: { pool: FwPool; modules: FxModule[]; shells: FwShells | null; children?: ReactNode }) {
  const phone = usePhone();
  const cols = phone ? 16 : 32;
  const [sort, setSort] = useState<Sort>("size");
  const [picked, setPicked] = useState<number | null>(null);
  const [over, setOver] = useState<number | null>(null);
  const items = useMemo(() => inStorage(pool, modules, shells), [pool, modules, shells]);
  const drawn = useMemo(() => rows(pool, items, cols), [pool, items, cols]);
  const sorted = useMemo(() => {
    const name = (a: StoredItem, b: StoredItem) => a.name.localeCompare(b.name);
    return [...items].sort((a, b) => (sort === "name" ? name(a, b) : sort === "type" ? typeOf(a).localeCompare(typeOf(b)) || name(a, b) : b.bytes - a.bytes || name(a, b)));
  }, [items, sort]);
  const lit = over ?? picked;
  const shown = items.find((x) => x.at === lit);
  const free = poolFree(pool);
  const largest = Math.max(1, ...items.map((x) => x.bytes));
  const { more, usual, own } = roomText(pool, modules);

  const line = (n: number, key: number) => (
    <div key={key} className="fw-stored-long">
      {size(n * cols * pool.step)} free
    </div>
  );
  return (
    <>
      {!children && (<p className="fw-note">
        {size(free)} of {size(pool.map.length * pool.step)} is free: room for about {more} more effect{more === 1 ? "" : "s"}
        {own ? ` of the size yours have on average (${size(usual)})` : ""}. Effects and shells share it.
      </p>)}
      <div className="fw-stored" style={{ "--cols": cols } as CSSProperties} aria-hidden onPointerLeave={() => setOver(null)}>
        {drawn.map((r, i) =>
          "free" in r ? (
            r.free >= LONG ? (
              line(r.free, i)
            ) : (
              Array.from({ length: r.free }, (_, k) => (
                <div key={`${i}.${k}`} className="fw-stored-row">
                  <span className="fw-stored-free" style={{ gridColumn: `span ${cols}` }} />
                </div>
              ))
            )
          ) : (
            <div key={i} className="fw-stored-row">
              {r.parts.map((p) =>
                p.item ? (
                  <span
                    key={p.from}
                    data-module={moduleOf(p.item)}
                    className={`fw-stored-item ${p.item.kind == null ? "fw-stored-shell" : ""} ${lit === p.item.at ? "fw-stored-lit" : lit != null ? "fw-stored-dim" : ""}`}
                    style={{ gridColumn: `span ${p.n}` }}
                    onPointerEnter={(e) => e.pointerType === "mouse" && setOver(p.item!.at)}
                    onClick={() => setPicked(picked === p.item!.at ? null : p.item!.at)}
                  >
                    {p.start && p.item.name}
                  </span>
                ) : (
                  <span key={p.from} className={p.kept ? "fw-stored-kept" : "fw-stored-free"} style={{ gridColumn: `span ${p.n}` }} title={p.kept ? "Kept for the lists and the shells' settings" : undefined}>
                    {p.kept && p.n > 8 && "Kept for the shells' settings"}
                  </span>
                ),
              )}
            </div>
          ),
        )}
      </div>
      <p className="fw-map-here">
        {shown ? (
          <>
            <strong>{shown.name}</strong> · {typeOf(shown)} · {size(shown.bytes)}
          </>
        ) : (
          `Each row is ${size(cols * pool.step)}. ${phone ? "Tap" : "Point at"} an effect to see what it is.`
        )}
      </p>
      {children}
      <div className="fw-stored-head">
        <h4>{items.length ? "What Takes the Most" : "Nothing Installed Yet"}</h4>
        {items.length > 1 && (
          <div className="choice-options" role="radiogroup" aria-label="Sort by">
            {SORTS.map((s) => (
              <button key={s.id} role="radio" aria-checked={sort === s.id} onClick={() => setSort(s.id)}>
                {s.name}
              </button>
            ))}
          </div>
        )}
      </div>
      <ul className="fw-stored-list">
        {sorted.map((x) => (
          <li key={x.at}>
            <button
              data-module={moduleOf(x)}
              className={x.kind == null ? "fw-stored-shell" : undefined}
              aria-pressed={picked === x.at}
              onClick={() => setPicked(picked === x.at ? null : x.at)}
              onPointerEnter={(e) => e.pointerType === "mouse" && setOver(x.at)}
              onPointerLeave={() => setOver(null)}
            >
              <span className="fw-stored-name">{x.name}</span>
              <span className="fw-stored-type">{typeOf(x)}</span>
              <span className="fw-stored-bar" aria-hidden>
                <span style={{ width: `${(x.bytes / largest) * 100}%` }} />
              </span>
              <span className="fw-parts-size">{size(x.bytes)}</span>
            </button>
          </li>
        ))}
      </ul>
    </>
  );
}
