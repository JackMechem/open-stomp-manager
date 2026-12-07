// Custom firmware (private): shown instead of the editor while a pedal running the Open Stomp firmware
// is connected. Its ten NAM and ten IR slots, with Import / Replace / Empty, and "Try a File" to play
// something without saving it.

import { ArrowClockwiseIcon, PlayIcon, TrashIcon, UploadSimpleIcon } from "@phosphor-icons/react";
import { open } from "@tauri-apps/plugin-dialog";
import { fwDelete, fwImport, fwRefresh, useFw, type FwKind } from "../fw";
import "./Models.css";
import "./CustomFirmware.css";

const FILTERS = {
  nam: { name: "NAM model (A2)", extensions: ["nam"] },
  ir: { name: "Impulse response (WAV)", extensions: ["wav", "wave"] },
};

async function pick(kind: FwKind | null): Promise<{ kind: FwKind; path: string } | null> {
  const picked = await open({
    title: kind === "nam" ? "Import NAM Model" : kind === "ir" ? "Import IR" : "Try a File",
    multiple: false,
    directory: false,
    filters: kind ? [FILTERS[kind]] : [{ name: "NAM model or IR", extensions: ["nam", "wav", "wave"] }],
  });
  if (typeof picked !== "string") return null;
  return { kind: kind ?? (picked.toLowerCase().endsWith(".nam") ? "nam" : "ir"), path: picked };
}

function SlotList({ kind, slots, busy }: { kind: FwKind; slots: (string | null)[]; busy: boolean }) {
  const used = slots.filter(Boolean).length;
  const what = kind === "nam" ? "NAM model" : "IR";
  return (
    <section className="slots" aria-label={kind === "nam" ? "Amp models" : "Cabinet IRs"}>
      <header className="slots-head">
        <div>
          <h2 className="section-title">{kind === "nam" ? "Amp Models" : "Cabinet IRs"}</h2>
          <p className="slots-sub">{kind === "nam" ? "NAM A2 captures (their A2-Lite part), for the Amp block" : "Impulse responses up to 85 ms, for the Cab block"}</p>
        </div>
        <span className="slots-count">{used} of 10 used</span>
      </header>
      <ol className="slot-list">
        {Array.from({ length: 10 }, (_, i) => {
          const name = slots[i] ?? null;
          return (
            <li key={i} className={`slot ${name ? "" : "slot-empty"}`}>
              <span className="slot-number">{String(i + 1).padStart(2, "0")}</span>
              <span className="slot-name" title={name ?? undefined}>{name ?? "Empty"}</span>
              <span className="slot-actions">
                <button
                  className="button button-small button-quiet"
                  disabled={!name || busy}
                  onClick={() => window.confirm(`Empty ${what} slot ${i + 1} (${name})?`) && fwDelete(kind, i)}
                >
                  <TrashIcon size={14} /> Empty
                </button>
                <button
                  className="button button-small"
                  disabled={busy}
                  title={`Import a ${what} into slot ${i + 1}`}
                  onClick={async () => {
                    const f = await pick(kind);
                    if (f && (!name || window.confirm(`Replace ${name} in slot ${i + 1}?`))) fwImport(kind, i, f.path);
                  }}
                >
                  <UploadSimpleIcon size={14} /> {name ? "Replace" : "Import"}
                </button>
              </span>
            </li>
          );
        })}
      </ol>
    </section>
  );
}

export default function CustomFirmware() {
  const fw = useFw();
  const busy = fw.busy != null;
  return (
    <div className="fw">
      <header className="fw-head">
        <div>
          <h1 className="fw-title">Open Stomp Firmware</h1>
          <p className="fw-sub">
            Connected on {fw.port}. Playing <b>{fw.amp ?? "no amp model"}</b> through <b>{fw.cab ?? "no IR"}</b>
            {fw.dsp != null && <> · DSP {fw.dsp.toFixed(1)} %</>}
          </p>
        </div>
        <div className="fw-actions">
          <button className="button button-quiet" disabled={busy} onClick={fwRefresh}>
            <ArrowClockwiseIcon size={15} /> Refresh
          </button>
          <button
            className="button"
            disabled={busy}
            title="Load a NAM model or IR into the pedal without saving it (it's gone after a power cycle)"
            onClick={async () => {
              const f = await pick(null);
              if (f) fwImport(f.kind, null, f.path);
            }}
          >
            <PlayIcon size={15} /> Try a File
          </button>
        </div>
      </header>
      {(fw.busy || fw.message) && (
        <p className={`fw-message ${fw.message?.error && !fw.busy ? "fw-error" : ""}`}>{fw.busy ? `${fw.busy}…` : fw.message?.text}</p>
      )}
      <div className="models-grid">
        <SlotList kind="nam" slots={fw.namSlots} busy={busy} />
        <SlotList kind="ir" slots={fw.irSlots} busy={busy} />
      </div>
    </div>
  );
}
