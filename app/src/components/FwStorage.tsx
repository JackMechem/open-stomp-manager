// Pedal Settings › Storage: the pedal's flash memory, by what is in it and as a map, and the firmware's own code space.
// Manage deletes what the user put there; the others are only to look at.

import { useEffect, useMemo, useState, type CSSProperties, type PointerEvent } from "react";
import { fwJob, setFwUi, useFw, useFwField, useFwUi } from "../fw";
import { buildOf } from "../fwData";
import { AREAS, codeMap, drawn, FLASH, hex, holdsAll, lost, parseMods, pieces, poolFree, shellsUsed, size, SQUARE, totals, type AreaId, type Piece, type View } from "../fwStorage";
import FwManage from "./FwManage";
import FwStored from "./FwStored";
import "./FwStorage.css";

type Page = "manage" | "overview" | "stored" | "map" | "firmware";
const PAGES: { id: Page; name: string }[] = [
  { id: "manage", name: "Manage" }, // (shared storage)
  { id: "overview", name: "Overview" },
  { id: "stored", name: "Effects and Shells" }, // (build 195: What Is Where)
  { id: "map", name: "Map" },
  { id: "firmware", name: "Firmware" },
];
const VIEWS: { id: View; name: string }[] = [
  { id: "stored", name: "What's Stored" },
  { id: "openstomp", name: "Open Stomp Update" },
  { id: "official", name: "Official Firmware" },
];
/** The storage from build 195 on. */
const ALL_NAME = "Models, IRs, Effects and Shells";
const COLS = 16;
const CELL = 20;
const BOX = 18;

const count = (n: number, one: string, many = `${one}s`) => (n ? [`${n} ${n === 1 ? one : many}`] : []);
const listed = (l: string[]) => (l.length < 2 ? l.join("") : `${l.slice(0, -1).join(", ")} and ${l[l.length - 1]}`);
const pct = (n: number, of: number) => `${(n / of) * 100}%`;

function Choice<T extends string>({ label, options, value, onChange }: { label: string; options: { id: T; name: string }[]; value: T; onChange: (v: T) => void }) {
  return (
    <div className="choice-options fw-map-views" role="radiogroup" aria-label={label}>
      {options.map((v) => (
        <button key={v.id} role="radio" aria-checked={value === v.id} onClick={() => onChange(v.id)}>
          {v.name}
        </button>
      ))}
    </div>
  );
}

/** What the map's list says about an area when a file of that kind is flashed. */
function change(view: View, id: AreaId): string {
  if (id === "startup") return view === "official" ? "Kept, only the spare copy is rewritten" : "Never touched";
  if (id === "firmware") return "Replaced";
  if (view === "openstomp" || id === "settings" || id === "empty") return id === "empty" || id === "leftover" ? "Not changed" : "Kept";
  if (id === "leftover") return "Written again";
  if (id === "nam" || id === "ir") return "1–10 kept, 11–100 overwritten";
  if (id === "presets") return "1–20 kept, 21–100 overwritten";
  return "Overwritten";
}

interface Part {
  name: string;
  bytes: number;
  colour: string;
  free?: boolean;
}

/** One bar to scale, and its parts listed with their sizes. */
function Parts({ parts, total, label }: { parts: Part[]; total: number; label: string }) {
  return (
    <div className="fw-parts">
      <div className="fw-bar" role="img" aria-label={`${label}, to scale. The list below says the same in words.`}>
        {parts.map((p) => (
          <span key={p.name} className={p.free ? "fw-bar-free" : undefined} style={{ width: pct(p.bytes, total), "--area": p.colour } as CSSProperties} title={`${p.name}: ${size(p.bytes)}`} />
        ))}
      </div>
      <ul className="fw-parts-list">
        {parts.map((p) => (
          <li key={p.name} style={{ "--area": p.colour } as CSSProperties}>
            <span className={p.free ? "fw-map-key fw-map-key-free" : "fw-map-key"} aria-hidden />
            <span className="fw-map-name">{p.name}</span>
            <span className="fw-parts-size">{size(p.bytes)}</span>
          </li>
        ))}
      </ul>
    </div>
  );
}

const COLOURS: Record<string, string> = {
  "Controls, Menus and Presets": "var(--map-firmware)",
  "Menu Text, Settings and Commands": "var(--map-firmware)",
  Sound: "var(--map-nam)",
  Screens: "var(--map-ir)",
  "USB and Bluetooth": "var(--map-presets)",
  "Effects System": "var(--map-effects)",
  "Built-in Effects (packed)": "var(--map-effects)",
  Fonts: "var(--map-shells)",
  "Experimental Shell (packed)": "var(--map-settings)",
};
const coloured = (l: { name: string; bytes: number }[]): Part[] => l.map((p) => ({ ...p, colour: COLOURS[p.name] ?? "var(--text-3)" }));

/** The firmware's own space: how full it is, and of what. */
function Firmware() {
  const mods = parseMods(useFw((s) => s.mods));
  const version = useFw((s) => s.version);
  const preset = useFwField((f) => `${f.preset} ${f.pgen}`);
  // (asked again a moment after a preset change, when its effects are loaded)
  useEffect(() => {
    fwJob({ type: "mods" });
    const t = setTimeout(() => fwJob({ type: "mods" }), 1500);
    return () => clearTimeout(t);
  }, [preset]);
  const build = buildOf(version);
  const { code, resources } = codeMap;
  const spare = code.size - code.used - code.effects;
  return (
    <>
      {build != null && build !== codeMap.build && (
        <p className="fw-note">
          The breakdown is of build {codeMap.build}, the one this Manager knows. Your pedal has build {build}, so its sizes differ a little.
        </p>
      )}
      <div className="fw-space">
        <h4>Code Memory</h4>
        <p>
          The pedal's fastest memory, {size(code.size)}. The firmware's code runs here, and so do the effects in your chain. This is what limits how much can be added to the
          firmware.
        </p>
        <Parts
          label="Code memory"
          total={code.size}
          parts={[
            ...coloured(code.parts),
            ...(mods
              ? [
                  { name: "Effects in This Preset", bytes: mods.code[0], colour: "var(--text)" },
                  { name: "Free for Effects", bytes: mods.code[1] - mods.code[0] + Math.max(0, spare), colour: "var(--text-3)", free: true },
                ]
              : [{ name: "Room for Effects", bytes: code.effects + Math.max(0, spare), colour: "var(--text-3)", free: true }]),
          ].filter((p) => p.bytes > 0)}
        />
      </div>
      <div className="fw-space">
        <h4>Resources</h4>
        <p>
          {size(resources.size)} of flash for what doesn't need the fastest memory: menu text, fonts, slower code and the built-in effects.{" "}
          {resources.size - resources.used < 0x4000 && `Nearly full: ${size(resources.size - resources.used)} left.`}
        </p>
        <Parts label="Resources" total={resources.size} parts={[...coloured(resources.parts), { name: "Free", bytes: resources.size - resources.used, colour: "var(--text-3)", free: true }]} />
      </div>
      {mods && (
        <div className="fw-space">
          <h4>Effects in This Preset</h4>
          <p>
            {mods.loaded.length
              ? `Code: ${size(mods.code[0])} of ${size(mods.code[1])}. Working memory, for delay and reverb times: ${size(mods.ram[0])} of ${size(mods.ram[1])}.`
              : "No effect in this preset uses it. The Amp, Cab, EQ, Gate and Wah are part of the firmware."}
          </p>
          {mods.loaded.length > 0 && (
            <table className="fw-space-table">
              <thead>
                <tr>
                  <th scope="col">Effect</th>
                  <th scope="col">Code</th>
                  <th scope="col">Memory</th>
                </tr>
              </thead>
              <tbody>
                {mods.loaded.map((m) => (
                  <tr key={m.slot}>
                    <td>{m.name}</td>
                    <td>{size(m.code)}</td>
                    <td>{size(m.ram)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>
      )}
    </>
  );
}

function Overview({ list, stored, all: everything }: { list: Piece[]; stored: Record<AreaId, string | null>; all: boolean }) {
  const sums = useMemo(() => totals(list), [list]);
  const shown = AREAS.flatMap((a) => (sums.has(a.id) ? [{ ...a, ...(everything && a.id === "pool" ? { name: ALL_NAME } : {}), ...sums.get(a.id)! }] : []));
  const largest = Math.max(...shown.map((a) => a.size));
  const all = (...ids: AreaId[]) => ids.reduce((n, id) => n + (sums.get(id)?.size ?? 0), 0);
  const yours = all("nam", "ir", "presets", "effects", "shells", "pool", "settings");
  return (
    <>
      <p className="fw-note">
        {size(yours)} is for what you put on the pedal and {size(all("firmware"))} is Open Stomp. {size(all("leftover"))} still holds SORAN's old firmware, which Open Stomp doesn't use{all("empty") > 0 && <>, and only {size(all("empty"))} is really empty</>}.
      </p>
      <div className="fw-bar fw-bar-tall" role="img" aria-label="The whole 16 MB, to scale. The list below says the same in words.">
        {shown.map((a) => (
          <span key={a.id} className={`fw-bar-area fw-map-${a.id}`} style={{ width: pct(a.size, FLASH) }} title={`${a.name}: ${size(a.size)}`}>
            <span className="fw-map-fill" style={{ width: pct(a.used, a.size) }} />
          </span>
        ))}
      </div>
      <ul className="fw-areas">
        {shown.map((a) => (
          <li key={a.id} className={`fw-map-${a.id}`}>
            <span className="fw-areas-text">
              <span className="fw-map-name">{a.name}</span>
              <span className="fw-map-what">{stored[a.id]}</span>
            </span>
            <span className="fw-areas-bar" aria-hidden>
              <span className="fw-bar-area" style={{ width: pct(a.size, largest) }}>
                <span className="fw-map-fill" style={{ width: pct(a.used, a.size) }} />
              </span>
            </span>
            <span className="fw-parts-size">{size(a.size)}</span>
          </li>
        ))}
      </ul>
      <p className="fw-note">Every bar is to the same scale. The solid part is used, the faint part is free.</p>
    </>
  );
}

function FlashMap({ list, stored, loses, all }: { list: Piece[]; stored: Record<AreaId, string | null>; loses: string[]; all: boolean }) {
  const [view, setView] = useState<View>("stored");
  const [at, setAt] = useState<number | null>(null);
  const [area, setArea] = useState<AreaId | null>(null);
  const marks = useMemo(() => drawn(list, view), [list, view]);
  const under = at == null ? null : (list.find((p) => at >= p.at && at < p.at + p.len) ?? null);
  const lit = area ?? under?.area ?? null;
  const present = new Set(list.map((p) => p.area));

  const point = (e: PointerEvent<SVGSVGElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    const x = ((e.clientX - r.left) / r.width) * COLS, y = ((e.clientY - r.top) / r.height) * COLS;
    const col = Math.floor(x), row = Math.floor(y);
    if (col < 0 || row < 0 || col >= COLS || row >= COLS) return setAt(null);
    const within = Math.min(0.999, Math.max(0, ((x - col) * CELL) / BOX));
    setAt((row * COLS + col) * SQUARE + Math.floor(within * SQUARE));
  };
  const about = (p: Piece) => (view === "stored" || p.area === "leftover" || p.area === "empty" ? "" : p.area === "firmware" ? " · Replaced" : !p.used ? "" : lost(view, p) ? " · Overwritten" : " · Kept");

  return (
    <>
      <Choice label="Show" options={VIEWS} value={view} onChange={setView} />
      <p className="fw-note" aria-live="polite">
        {view === "stored"
          ? "The memory in its real order: each row is 1 MB, each square 64 KB. Solid is used, faint is a free slot, an outline is empty."
          : view === "openstomp"
            ? "Installing or updating Open Stomp replaces the firmware (striped). Everything else stays."
            : loses.length
              ? `Going back to SORAN's official firmware overwrites ${listed(loses)} on this pedal (striped). Back up its data first (Status & Backup): that holds all of it.`
              : "Going back to SORAN's official firmware replaces Open Stomp (striped). Nothing you stored on this pedal is in the part it overwrites."}
      </p>
      <div className="fw-map">
        <div>
          <div className="fw-map-chart">
            <div className="fw-map-rows" aria-hidden>
              {Array.from({ length: COLS }, (_, i) => (
                <span key={i}>{i} MB</span>
              ))}
            </div>
            <svg viewBox={`0 0 ${COLS * CELL} ${COLS * CELL}`} role="img" aria-label="Map of the pedal's flash memory. The list next to it says the same in words." onPointerMove={point} onPointerDown={point} onPointerLeave={(e) => e.pointerType === "mouse" && setAt(null)}>
              <defs>
                <pattern id="fw-map-over" width="5" height="5" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">
                  <rect width="2" height="5" className="fw-map-stripe" />
                </pattern>
                <clipPath id="fw-map-squares">
                  {Array.from({ length: COLS * COLS }, (_, i) => (
                    <rect key={i} x={(i % COLS) * CELL} y={Math.floor(i / COLS) * CELL} width={BOX} height={BOX} rx="2.5" />
                  ))}
                </clipPath>
              </defs>
              <g clipPath="url(#fw-map-squares)">
                {marks.map((m) => {
                  const box = { x: (m.square % COLS) * CELL + m.from * BOX, y: Math.floor(m.square / COLS) * CELL, width: (m.to - m.from) * BOX, height: BOX };
                  return (
                    <g key={`${m.square}-${m.from}`} className={`fw-map-${m.look}`} opacity={lit && lit !== m.area ? 0.35 : 1}>
                      <rect {...box} className={m.used ? "fw-map-on" : "fw-map-off"} />
                      {m.written && m.used && <rect {...box} fill="url(#fw-map-over)" />}
                    </g>
                  );
                })}
              </g>
            </svg>
          </div>
          <p className="fw-map-here">
            {under ? (
              <>
                <span>{hex(under.at)}</span> {under.label}
                {about(under)}
              </>
            ) : (
              "Point at a square, or tap it, to see what is there."
            )}
          </p>
        </div>
        <ul className="fw-map-legend">
          {AREAS.filter((a) => present.has(a.id)).map((a) => (
            <li key={a.id} className={`fw-map-${a.id}`} onPointerEnter={() => setArea(a.id)} onPointerLeave={() => setArea(null)}>
              <span className="fw-map-key" aria-hidden />
              <span className="fw-map-name">{all && a.id === "pool" ? ALL_NAME : a.name}</span>
              <span className={view !== "stored" && change(view, a.id).toLowerCase().includes("overwritten") ? "fw-map-what fw-map-warn" : "fw-map-what"}>{view === "stored" ? stored[a.id] : change(view, a.id)}</span>
            </li>
          ))}
        </ul>
      </div>
    </>
  );
}

export default function FwStorage() {
  const namSlots = useFw((s) => s.namSlots);
  const irSlots = useFw((s) => s.irSlots);
  const presets = useFw((s) => s.presets);
  const fxStore = useFw((s) => s.fxStore);
  const shells = useFw((s) => s.shells);
  const pool = useFw((s) => s.pool);
  const modules = useFw((s) => s.modules);
  // (again when an effect or a shell came or went)
  const shared = fxStore?.big != null;
  const namAt = useFw((s) => s.namAt);
  const irAt = useFw((s) => s.irAt);
  const roomFree = useFw((s) => s.room?.free);
  const all = pool != null && holdsAll(pool);
  const installed = `${fxStore?.used} ${fxStore?.free} ${shells && shellsUsed(shells)} ${roomFree}`;
  useEffect(() => {
    if (shared) fwJob({ type: "pool" });
  }, [shared, installed]);
  const model = useFwField((f) => Number(f.model) || 0);
  const asked = useFwUi((u) => u.storage);
  const page: Page = asked === "manage" && !shared ? "overview" : (asked ?? (shared ? "manage" : "overview"));
  const setPage = (storage: Page) => setFwUi({ storage });
  const list = useMemo(() => pieces({ model, namSlots, irSlots, presets, fxStore, shells, pool, modules: modules ?? [], namAt, irAt }), [model, namSlots, irSlots, presets, fxStore, shells, pool, modules, namAt, irAt]);

  const slots = (l: (string | null)[]) => (l.length ? `${l.filter((x) => x != null).length} of ${l.length} slots used` : "Reading…");
  const stored: Record<AreaId, string | null> = {
    firmware: "Open Stomp: two copies of its code (one per kind of pedal), menus, fonts and built-in effects",
    nam: slots(namSlots),
    ir: slots(irSlots),
    presets: slots(presets),
    effects: fxStore && `${fxStore.used} of ${fxStore.places} places used`,
    shells: shells && `${shellsUsed(shells)} of ${shells.most} places used`,
    pool: pool
      ? `${[...(all ? [...count(namSlots.filter(Boolean).length, "model"), ...count(irSlots.filter(Boolean).length, "IR")] : []), ...count(fxStore?.used ?? 0, "effect"), ...count(shells ? shellsUsed(shells) : 0, "shell")].join(all ? ", " : " and ") || "Nothing"} ${all ? "stored" : "installed"}, ${size(poolFree(pool))} free`
      : "Reading…",
    settings: "Pedal settings",
    startup: "Never touched, so a failed update can be repeated",
    leftover: "Left from the official firmware: room for Open Stomp to grow, and your own IRs from it",
    empty: "Nothing here",
  };
  // (build 195: the slots are pieces of the storage, a fitted filter beside its model)
  const gone = (id: AreaId) => list.filter((p) => (all && id !== "presets" ? p.area === "pool" && p.look === id && !p.label.startsWith("Fitted") : p.area === id) && p.used && lost("official", p)).length;
  const loses = [
    ...count(gone("nam"), "NAM model"),
    ...count(gone("ir"), "IR"),
    ...count(gone("presets"), "preset"),
    ...count(fxStore?.used ?? 0, "installed effect"),
    ...count(shells ? shellsUsed(shells) : 0, "installed shell"),
  ];

  return (
    <section className="settings-group fw-storage">
      <div className="settings-group-head">
        <h3>Storage</h3>
        <p>{page === "manage" ? (all ? "The models, IRs, effects and shells on your pedal. They share one space." : "The effects and shells you installed. They share one space.") : "What fills the pedal's 16 MB of flash memory."}</p>
      </div>
      <Choice label="Storage view" options={PAGES.filter((p) => (p.id === "stored" ? pool : p.id === "manage" ? shared : true)).map((p) => (all && p.id === "stored" ? { ...p, name: "What Is Where" } : p))} value={page} onChange={setPage} />
      {page === "manage" ? <FwManage /> : page === "overview" ? <Overview list={list} stored={stored} all={all} /> : page === "stored" && pool ? <FwStored pool={pool} /> : page === "map" ? <FlashMap list={list} stored={stored} loses={loses} all={all} /> : <Firmware />}
    </section>
  );
}
