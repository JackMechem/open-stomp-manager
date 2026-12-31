// The top bar's Storage readout, beside the DSP's (the Beta layout): how full the space is that installed effects and shells
// share (firmware build 194), by type. A click opens Pedal Settings › Storage › Effects and Shells.

import { useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { useSteadyName } from "../announce";
import { setFwUi, useFw } from "../fw";
import { kindBlock, kindName, MODULE_KINDS } from "../fwModules";
import { BLOCKS } from "../fwParams";
import { size } from "../fwStorage";
import { goToPage } from "./CustomFirmware";
import { STORAGE_PAGE } from "./FwSettings";
import "./FwDsp.css";

/** What a file takes: whole sectors, with its record. */
const taken = (bytes: number) => Math.ceil((bytes + 64) / 4096) * 4096;

export default function FwStorageButton() {
  const store = useFw((s) => s.fxStore);
  const modules = useFw((s) => s.modules);
  const shells = useFw((s) => s.shells);
  const button = useRef<HTMLButtonElement>(null);
  const [at, setAt] = useState<{ top: number; left: number } | null>(null);
  const parts = useMemo(() => {
    const installed = (modules ?? []).filter((m) => m.where === "installed");
    const own = (shells?.list ?? []).filter((x) => !x.factory);
    return [
      ...MODULE_KINDS.map(({ kind }) => {
        const of = installed.filter((m) => m.kind === kind);
        return { name: kindName(kind), module: BLOCKS.find((b) => b.id === kindBlock(kind))?.module as string | undefined, count: of.length, bytes: of.reduce((n, m) => n + taken(m.size), 0) };
      }),
      { name: "Shells", module: undefined, count: own.length, bytes: own.reduce((n, x) => n + taken(x.size), 0) },
    ].filter((p) => p.count);
  }, [modules, shells]);
  const free = store?.free ?? 0;
  const used = parts.reduce((n, p) => n + p.bytes, 0);
  const all = used + free;
  const pct = all ? (used / all) * 100 : 0;
  const full = store?.big === 0;
  const name = useSteadyName(`Storage ${Math.round(pct)}% used, ${size(free)} free`);
  if (store?.big == null || modules == null || !all) return null;
  const show = () => {
    const r = button.current?.getBoundingClientRect();
    if (r) setAt({ top: r.bottom + 6, left: Math.max(8, Math.min(window.innerWidth - 288, r.left + r.width / 2 - 140)) });
  };
  const hide = () => setAt(null);
  const bar = (
    <span className="dsp-bar" aria-hidden>
      {parts.map((p) => (
        <span key={p.name} data-module={p.module} className={p.module ? undefined : "storage-shells"} style={{ width: `${(p.bytes / all) * 100}%` }} />
      ))}
    </span>
  );
  return (
    <>
      <button
        ref={button}
        className={`dsp-button storage-button ${full ? "dsp-warn" : ""}`}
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
          setFwUi({ group: STORAGE_PAGE, storage: "stored" });
          goToPage("settings");
        }}
      >
        <span className="dsp-label">Storage</span>
        {bar}
        <b>{Math.round(pct)}%</b>
      </button>
      {at &&
        createPortal(
          <div className="dsp-flyout" style={at} aria-hidden>
            <div className="dsp-flyout-head">
              <span>Effects and Shells</span>
              <b>{size(free)} free</b>
            </div>
            {bar}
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
            {full && <p>Full: delete an installed effect or shell to install another.</p>}
          </div>,
          document.body,
        )}
    </>
  );
}
