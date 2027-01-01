// Custom firmware: the crashes and hangs saved on the pedal (build 171: `crashlog`), on Status & Backup.

import { CopyIcon, FloppyDiskIcon, TrashIcon } from "@phosphor-icons/react";
import { invoke } from "@tauri-apps/api/core";
import { save } from "@tauri-apps/plugin-dialog";
import { useEffect, useState } from "react";
import { ask } from "../dialogs";
import { fwJob, useFw, type FwCrash } from "../fw";
import { buildOf } from "../fwData";

/** How long the pedal had run. */
function ran(ms: number) {
  const s = Math.floor(ms / 1000);
  const [h, m] = [Math.floor(s / 3600), Math.floor(s / 60) % 60];
  return h ? `${h} h ${m} min` : m ? `${m} min ${s % 60} s` : `${s} s`;
}
const name = (c: FwCrash) => (c.hang ? "Hang" : "Crash");

export default function FwCrashes() {
  const crashes = useFw((s) => s.crashes);
  const version = useFw((s) => s.version);
  const connected = useFw((s) => s.connected);
  const busy = useFw((s) => s.busy != null);
  const [copied, setCopied] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  // (one may have come since connecting: the pedal goes on after some)
  useEffect(() => {
    if (connected) fwJob({ type: "crashes" });
  }, [connected]);
  const old = connected && version != null && (buildOf(version) ?? 0) < 171;
  const report = () => [`Pedal firmware: ${version ?? "unknown"}`, ...(crashes ?? []).map((c) => c.text)].join("\n");
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(report());
      setCopied(true);
      setTimeout(() => setCopied(false), 2000);
    } catch {
      setProblem("Couldn't copy it. Save it to a file instead.");
    }
  };
  const toFile = async () => {
    const path = await save({ title: "Save Crash Log", defaultPath: "Open Stomp crashes.txt", filters: [{ name: "Text", extensions: ["txt"] }] });
    if (path) await invoke("crashes_save", { path, text: report() + "\n" }).then(() => setProblem(null), (e) => setProblem(String(e)));
  };
  const clear = async () => {
    if (await ask({ title: "Delete Saved Crashes?", text: "They are deleted from the pedal. Save or copy them first if you want to report them.", yes: "Delete", danger: true })) fwJob({ type: "crashesClear" });
  };
  return (
    <section className="settings-group">
      <div className="settings-group-head">
        <h3>Crash Log</h3>
        <p>When the pedal crashes or hangs, it saves where. Put it in a bug report: no photo of the screen is needed.</p>
      </div>
      {!crashes ? (
        <p className="faint">{!connected ? "The pedal is not connected." : old ? "This needs newer firmware: update the pedal." : "Reading…"}</p>
      ) : crashes.length === 0 ? (
        <p className="faint">No crashes saved.</p>
      ) : (
        <>
          {[...crashes].reverse().map((c, i) => (
            <div key={i} className="info-row" title={c.text}>
              <span>
                {name(c)}, build {c.build}
              </span>
              <span>
                After {ran(c.ms)}
                {c.dsp != null && ` · DSP ${Math.round(c.dsp)}%`} · {c.pc}
              </span>
            </div>
          ))}
          <div className="settings-buttons">
            <button className="button button-small" onClick={() => void copy()}>
              <CopyIcon size={14} /> {copied ? "Copied" : "Copy for Bug Report"}
            </button>
            <button className="button button-small" onClick={() => void toFile()}>
              <FloppyDiskIcon size={14} /> Save…
            </button>
            <button className="button button-small button-quiet" disabled={busy} onClick={() => void clear()}>
              <TrashIcon size={14} /> Delete…
            </button>
          </div>
        </>
      )}
      {problem && <p className="faint" role="alert">{problem}</p>}
    </section>
  );
}
