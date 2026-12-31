// The top bar's Storage readout, beside the DSP's (the Beta layout): how full the space is that installed effects and shells
// share (firmware build 194; from build 195 the models and IRs too), by type. A click opens a popup with all of it: what is where, what takes the most, and the slots.

import { useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { useSteadyName } from "../announce";
import { fwJob, setFwUi, useFw, useFwUi, type FwSlotAt } from "../fw";
import { kindBlock, kindName, MODULE_KINDS } from "../fwModules";
import { BLOCKS } from "../fwParams";
import { size } from "../fwStorage";
import { goToPage } from "./CustomFirmware";
import { Usage } from "./FwDsp";
import { STORAGE_PAGE } from "./FwSettings";
import FwStored, { roomText } from "./FwStored";
import { buildOf } from "../fwData";
import { Modal } from "./Modal";
import "./FwDsp.css";
import "./FwStorage.css";

/** What a file takes: whole sectors, with its record. */
const taken = (bytes: number) => Math.ceil((bytes + 64) / 4096) * 4096;
/** The sectors from the one it starts in to its last. */
const sectors = (at: number, bytes: number) => (bytes ? Math.ceil(((at % 4096) + bytes) / 4096) * 4096 : 0);

interface Part {
  name: string;
  module?: string;
  count: number;
  bytes: number;
}

/** How full it is, by type. null: older firmware, or not read yet. */
function useStorage() {
  const store = useFw((s) => s.fxStore);
  const modules = useFw((s) => s.modules);
  const shells = useFw((s) => s.shells);
  // build 195: the slots are in it too
  const room = useFw((s) => s.room);
  const namAt = useFw((s) => s.namAt);
  const irAt = useFw((s) => s.irAt);
  return useMemo(() => {
    if (store?.big == null || modules == null) return null;
    const installed = modules.filter((m) => m.where === "installed");
    const own = (shells?.list ?? []).filter((x) => !x.factory);
    const slots = (name: string, module: string, list: (FwSlotAt | null)[]): Part => {
      const of = list.filter((p) => p != null);
      return { name, module, count: of.length, bytes: of.reduce((n, p) => n + sectors(p.at, p.bytes) + sectors(p.lightAt, p.lightBytes), 0) };
    };
    const parts: Part[] = [
      ...(room ? [slots("Amp Models", "amp", namAt), slots("Cabinet IRs", "cab", irAt)] : []),
      ...MODULE_KINDS.map(({ kind }) => {
        const of = installed.filter((m) => m.kind === kind);
        return { name: kindName(kind), module: BLOCKS.find((b) => b.id === kindBlock(kind))?.module, count: of.length, bytes: of.reduce((n, m) => n + taken(m.size), 0) };
      }),
      { name: "Shells", count: own.length, bytes: own.reduce((n, x) => n + taken(x.size), 0) },
    ].filter((p) => p.count);
    const free = room ? room.free : (store.free ?? 0);
    const all = parts.reduce((n, p) => n + p.bytes, 0) + free;
    return all ? { parts, free, all, pct: ((all - free) / all) * 100, full: store.big === 0, everything: room != null } : null;
  }, [store, modules, shells, room, namAt, irAt]);
}

const Bar = ({ parts, all }: { parts: Part[]; all: number }) => (
  <span className="dsp-bar" aria-hidden>
    {parts.map((p) => (
      <span key={p.name} data-module={p.module} className={p.module ? undefined : "storage-shells"} style={{ width: `${(p.bytes / all) * 100}%` }} />
    ))}
  </span>
);

const Types = ({ parts }: { parts: Part[] }) => (
  <ul className="dsp-list">
    {parts.map((p) => (
      <li key={p.name}>
        <span className={`dsp-dot ${p.module ? "" : "storage-shells"}`} data-module={p.module} />
        <span className="dsp-name">
          {p.name}
          <span className="dsp-note">{p.count}</span>
        </span>
        <span className="dsp-pct">{size(p.bytes)}</span>
      </li>
    ))}
  </ul>
);

const full_ = (everything: boolean) => (everything ? "Full: delete a model, IR, effect or shell to make room." : "Full: delete an installed effect or shell to install another.");

export default function FwStorageButton() {
  const st = useStorage();
  const open = useFwUi((s) => s.stored);
  const button = useRef<HTMLButtonElement>(null);
  const [at, setAt] = useState<{ top: number; left: number } | null>(null);
  const name = useSteadyName(st ? `Storage ${Math.round(st.pct)}% used, ${size(st.free)} free` : "Storage");
  if (!st) return null;
  const { parts, free, all, pct, full, everything } = st;
  const show = () => {
    const r = button.current?.getBoundingClientRect();
    if (r) setAt({ top: r.bottom + 6, left: Math.max(8, Math.min(window.innerWidth - 288, r.left + r.width / 2 - 140)) });
  };
  const hide = () => setAt(null);
  return (
    <>
      <button
        ref={button}
        className={`dsp-button storage-button ${full ? "dsp-warn" : ""}`}
        aria-haspopup="dialog"
        aria-expanded={open}
        aria-label={name["aria-label"]}
        onPointerEnter={(e) => e.pointerType === "mouse" && show()}
        onPointerLeave={hide}
        onFocus={(e) => {
          name.onFocus();
          if (e.currentTarget.matches(":focus-visible")) show();
        }}
        onBlur={() => {
          name.onBlur();
          hide();
        }}
        onKeyDown={(e) => e.key === "Escape" && hide()}
        onClick={() => {
          hide();
          setFwUi({ stored: !open });
        }}
      >
        <span className="dsp-label">Storage</span>
        <Bar parts={parts} all={all} />
        <b>{Math.round(pct)}%</b>
      </button>
      {at &&
        !open &&
        createPortal(
          <div className="dsp-flyout" style={at} aria-hidden>
            <div className="dsp-flyout-head">
              <span>{everything ? "Storage" : "Effects and Shells"}</span>
              <b>{size(free)} free</b>
            </div>
            <Bar parts={parts} all={all} />
            <Types parts={parts} />
            {full && <p>{full_(everything)}</p>}
          </div>,
          document.body,
        )}
    </>
  );
}

export function FwStoragePopup() {
  const open = useFwUi((s) => s.stored);
  return open ? <StorageDetails /> : null;
}

function StorageDetails() {
  const most = useFw((f) => f.fxStore?.places ?? 256);
  const st = useStorage();
  const pool = useFw((s) => s.pool);
  const build = buildOf(useFw((s) => s.version));
  const modules = useFw((s) => s.modules);
  const nam = useFw((s) => s.namSlots);
  const ir = useFw((s) => s.irSlots);
  const presets = useFw((s) => s.presets);
  // (again when an effect or a shell came or went)
  const key = st && `${st.free} ${st.parts.map((p) => p.count).join()}`;
  useEffect(() => {
    if (key) fwJob({ type: "pool" });
  }, [key]);
  const close = () => setFwUi({ stored: false });
  const slots = (label: string, list: (string | null)[]) => {
    const used = list.filter((x) => x != null).length;
    return list.length > 0 && <Usage label={label} used={used} total={list.length} text={`${used} of ${list.length}`} />;
  };
  const fixed = (
    <section className="storage-slots">
      <div className="dsp-section-head">
        <h3>Slots</h3>
        <button
          className="link"
          onClick={() => {
            setFwUi({ stored: false, group: STORAGE_PAGE, storage: "overview" });
            goToPage("settings");
          }}
        >
          All of the Pedal's Memory
        </button>
      </div>
      <ul className="dsp-usages">
        {slots("Amp Models", nam)}
        {slots("Cabinet IRs", ir)}
        {slots("Presets", presets)}
      </ul>
    </section>
  );
  return (
    <Modal title="Storage" className="dsp-popup storage-popup fw-storage" onClose={close}>
      {st && (
        <section>
          <div className="dsp-total-row">
            <b>{Math.round(st.pct)}%</b>
            <span>
              {size(st.free)} free{st.everything ? "" : " for effects and shells"}{pool && modules ? ` · room for about ${roomText(pool, modules, most, build).more} more effects` : ""}
            </span>
          </div>
          <Bar parts={st.parts} all={st.all} />
          <Types parts={st.parts} />
          {st.full && <p className="dsp-hint">{full_(st.everything)}</p>}
        </section>
      )}
      {pool ? (
        <section className="storage-where">
          <div className="dsp-section-head">
            <h3>Where It Is</h3>
          </div>
          <FwStored pool={pool}>
            {fixed}
          </FwStored>
        </section>
      ) : (
        fixed
      )}
    </Modal>
  );
}
