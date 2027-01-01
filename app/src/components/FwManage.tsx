// Pedal Settings › Storage › Manage: everything the user put on the pedal, what takes the most first, to tick and delete. When
// something didn't fit, it is said on top, with how much it needs, and installed from here once there is room.

import { MagnifyingGlassIcon, TrashIcon, XIcon } from "@phosphor-icons/react";
import { useEffect, useMemo, useState } from "react";
import { useAnnounce, useAnnounceFound } from "../announce";
import { useFw } from "../fw";
import { deleteThings, fits, presetList, setNeed, taken, useNeed, useThings, type Need, type Thing } from "../fwManage";
import { size } from "../fwStorage";
import { Bar, useStorage } from "./FwStorageUse";
import "./FwDsp.css";
import "./FwManage.css";

type Sort = "size" | "name" | "type";
const SORTS: { id: Sort; name: string }[] = [
  { id: "size", name: "Size" },
  { id: "name", name: "Name" },
  { id: "type", name: "Type" },
];
type Show = "all" | Thing["what"] | "unused";
const SHOWS: { id: Show; name: string }[] = [
  { id: "all", name: "All" },
  { id: "nam", name: "Models" },
  { id: "ir", name: "IRs" },
  { id: "effect", name: "Effects" },
  { id: "shell", name: "Shells" },
  { id: "unused", name: "Not in a Preset" },
];
const inShow = (x: Thing, s: Show) => s === "all" || (s === "unused" ? x.presets?.length === 0 : x.what === s);

/** What didn't fit, how much is missing, and Install once it fits. `picked`: what the ticked ones would give back. */
function NeedBox({ need, free, picked }: { need: Need; free: number; picked: number }) {
  const room = useFw((s) => s.room);
  const fxStore = useFw((s) => s.fxStore);
  const shells = useFw((s) => s.shells);
  const busy = useFw((s) => s.busy != null);
  const ready = fits(need, { room, fxStore, shells });
  const bytes = need.what === "files" ? need.bytes : taken(need.bytes);
  const most = need.what === "effect" && fxStore && fxStore.used >= fxStore.places ? `The pedal keeps at most ${fxStore.places} effects.` : need.what === "shell" && shells && shells.list.filter((x) => !x.factory).length >= shells.most ? `The pedal keeps at most ${shells.most} shells.` : null;
  const title = ready ? `There's room for ${need.name} now` : `No room for ${need.name}`;
  useAnnounce(title, !ready);
  const text = ready
    ? null
    : most
      ? `${most} Delete one first.`
      : picked > 0 && free + picked >= bytes
        ? `It takes ${size(bytes)}. Deleting what you ticked leaves ${size(free + picked)} free, which is enough.`
        : free >= bytes
          ? `It takes ${size(bytes)}. ${size(free)} is free, but not in one piece: delete a little more.`
          : `It takes ${size(bytes)}, and ${free ? size(free) : "nothing"} is free. Delete at least ${size(bytes - free - picked)}${picked ? " more" : ""}.`;
  return (
    <div className={`fw-need ${ready ? "fw-need-ready" : ""}`}>
      <div>
        <strong>{title}</strong>
        {text && <p>{text}</p>}
      </div>
      {ready && (
        <button
          className="button button-primary"
          disabled={busy}
          onClick={() => {
            setNeed(null);
            need.retry();
          }}
        >
          {need.action ?? "Install"}
        </button>
      )}
      <button className="icon-button" aria-label="Dismiss" title="Dismiss" onClick={() => setNeed(null)}>
        <XIcon size={15} />
      </button>
    </div>
  );
}

function use(x: Thing) {
  if (x.what === "shell") return x.inUse ? "In use" : null;
  return x.presets == null ? null : x.presets.length ? `Used in ${presetList(x.presets)}` : "Not in a preset";
}

export default function FwManage() {
  const st = useStorage();
  const things = useThings();
  const need = useNeed();
  const busy = useFw((s) => s.busy != null);
  const usb = useFw((s) => s.transport === "usb");
  const [sort, setSort] = useState<Sort>("size");
  const [show, setShow] = useState<Show>("all");
  const [query, setQuery] = useState("");
  const [ticked, setTicked] = useState<Set<string>>(new Set());
  // (what is gone isn't ticked any more)
  useEffect(() => {
    setTicked((t) => {
      const left = [...t].filter((k) => things.some((x) => x.key === k));
      return left.length === t.size ? t : new Set(left);
    });
  }, [things]);
  const q = query.trim().toLowerCase();
  const rows = useMemo(() => {
    const name = (a: Thing, b: Thing) => a.name.localeCompare(b.name, undefined, { numeric: true });
    return things
      .filter((x) => inShow(x, show) && (!q || x.name.toLowerCase().includes(q)))
      .sort((a, b) => (sort === "name" ? name(a, b) : sort === "type" ? a.type.localeCompare(b.type) || b.bytes - a.bytes || name(a, b) : b.bytes - a.bytes || name(a, b)));
  }, [things, show, q, sort]);
  useAnnounceFound(q, rows.length, "item");
  const chosen = things.filter((x) => ticked.has(x.key));
  const picked = chosen.reduce((n, x) => n + x.bytes, 0);
  const largest = Math.max(1, ...things.map((x) => x.bytes));
  const allOn = rows.length > 0 && rows.every((x) => ticked.has(x.key));
  const toggle = (keys: string[], on: boolean) =>
    setTicked((t) => {
      const n = new Set(t);
      keys.forEach((k) => (on ? n.add(k) : n.delete(k)));
      return n;
    });
  if (!st) return <p className="fw-note">Reading what is on the pedal…</p>;
  const shows = SHOWS.filter((s) => s.id === "all" || things.some((x) => inShow(x, s.id)));
  return (
    <div className="fw-manage">
      {need && <NeedBox need={need} free={st.free} picked={picked} />}
      <div className="fw-manage-total">
        <p>
          <b>{size(st.free)} free</b> of {size(st.all)}
        </p>
        <Bar parts={st.parts} all={st.all} />
      </div>
      <div className="fw-manage-tools">
        <label className="fx-search fw-manage-search">
          <MagnifyingGlassIcon size={15} aria-hidden />
          <input value={query} placeholder="Search" aria-label="Search what is on the pedal" onChange={(e) => setQuery(e.target.value)} onKeyDown={(e) => e.key === "Escape" && setQuery("")} />
          {query && (
            <button className="fx-search-clear" aria-label="Clear the search" onClick={() => setQuery("")}>
              <XIcon size={13} weight="bold" />
            </button>
          )}
        </label>
        <div className="choice-options" role="radiogroup" aria-label="Show">
          {shows.map((s) => (
            <button key={s.id} role="radio" aria-checked={show === s.id} onClick={() => setShow(s.id)}>
              {s.name}
            </button>
          ))}
        </div>
      </div>
      <div className="fw-manage-card">
        <div className="fw-manage-head">
          <label>
            <input type="checkbox" checked={allOn} disabled={!rows.length} onChange={(e) => toggle(rows.map((x) => x.key), e.target.checked)} />
            <span>{q || show !== "all" ? "Select These" : "Select All"}</span>
          </label>
          <div className="fw-manage-sort" role="radiogroup" aria-label="Sort by">
            <span aria-hidden>Sort by</span>
            {SORTS.map((s) => (
              <button key={s.id} role="radio" aria-checked={sort === s.id} onClick={() => setSort(s.id)}>
                {s.name}
              </button>
            ))}
          </div>
        </div>
        {rows.length === 0 && <p className="fw-manage-none">{things.length ? "Nothing matches." : "Nothing installed yet. Built-in effects and shells don't take any of this space."}</p>}
        <ul className="fw-manage-list">
          {rows.map((x) => {
            const where = use(x);
            return (
              <li key={x.key}>
                <label data-module={x.module} className={x.what === "shell" ? "fw-manage-shell" : undefined}>
                  <input type="checkbox" checked={ticked.has(x.key)} onChange={(e) => toggle([x.key], e.target.checked)} />
                  <span className="fw-manage-text">
                    <span className="fw-manage-name" title={x.name}>
                      {x.name}
                    </span>
                    <span className="fw-manage-sub">
                      {x.type}
                      {x.filter && ", with fitted filter"}
                      {where && ` · ${where}`}
                    </span>
                  </span>
                  <span className="fw-manage-bar" aria-hidden>
                    <span style={{ width: `${(x.bytes / largest) * 100}%` }} />
                  </span>
                  <span className="fw-manage-size">{size(x.bytes)}</span>
                </label>
              </li>
            );
          })}
        </ul>
      </div>
      {!usb && things.length > 0 && <p className="fw-note">Which presets use what is only shown over USB.</p>}
      {chosen.length > 0 && (
        <div className="fw-picked" role="group" aria-label="Selected">
          <span aria-live="polite">
            <b>{chosen.length} selected</b> · frees {size(picked)}
          </span>
          <button className="button button-small button-quiet" onClick={() => setTicked(new Set())}>
            Clear
          </button>
          <button className="button button-small button-danger" disabled={busy} onClick={() => void deleteThings(chosen)}>
            <TrashIcon size={14} /> Delete
          </button>
        </div>
      )}
    </div>
  );
}
