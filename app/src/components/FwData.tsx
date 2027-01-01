// Pedal data (custom firmware): back up the pedal's NAM / IR slots, presets, settings, effects and shells to an .osdata file, and put
// one back. On the Status page, and in the Install page (before installing the original firmware, and after coming
// back to Open Stomp). The work runs in the fw worker (fw.rs); fwData.ts keeps the list of files.

import { open } from "@tauri-apps/plugin-dialog";
import { ArrowCounterClockwiseIcon, CaretDownIcon, CaretUpIcon, FolderOpenIcon, StopIcon } from "@phosphor-icons/react";
import { useEffect, useState } from "react";
import { fwCancel, fwJob, useFw } from "../fw";
import { buildOf, checkData, counts, firmwareText, holdsEffects, openDataFolder, refreshData, revealData, useData, type Converted, type DataCheck, type DataInfo } from "../fwData";
import "./Settings.css";
import { useAnnounce } from "../announce";
import Progress from "./Progress";
import "./FwData.css";
import { dateTime } from "../text";

/** The restore's final instruction (fw_data.rs RESTART). */
export const RESTART = "Done. Switch the pedal off and on now, before changing anything on it.";

function when(iso: string) {
  return dateTime(iso);
}

/** Why the pedal connected now can't do this (build 66 to back up, 67 to restore), or null. */
export function useDataBlocked(build: 66 | 67): string | null {
  const connected = useFw((s) => s.connected);
  const transport = useFw((s) => s.transport);
  const version = useFw((s) => s.version);
  if (!connected) return "Connect the pedal with Open Stomp over USB.";
  if (transport !== "usb") return "This needs the USB cable. It isn't possible over Bluetooth.";
  const b = buildOf(version);
  if (b == null || b < build) return `This needs Open Stomp build ${build} or later; the pedal runs ${version ? firmwareText(version) : "an older build"}.`;
  return null;
}

/** After a restore wrote to the pedal: the one thing to do now. */
export function RestartBanner() {
  const needed = useFw((s) => s.restartNeeded);
  useAnnounce(needed ? RESTART : null, true);
  if (!needed) return null;
  return (
    <div className="fw-data-restart">
      <strong>{RESTART}</strong>
      <p>Until it restarts the pedal doesn't save its settings, and the Manager sends it nothing else.</p>
    </div>
  );
}

/** The worker's progress and its last message, for data jobs shown outside the custom firmware pages. */
export function DataActivity() {
  const busy = useFw((s) => s.busy);
  const progress = useFw((s) => s.progress);
  const cancellable = useFw((s) => s.cancellable);
  const message = useFw((s) => s.message);
  if (!busy && !message) return null;
  return (
    <div className={`fw-message ${message?.error && !busy ? "fw-error" : ""}`}>
      <span className="fw-message-text">{busy ?? message?.text}</span>
      {busy && progress && (
        <Progress className="move-bar fw-progress" label="Progress" done={progress[0]} total={progress[1]} />
      )}
      {busy && cancellable && (
        <button className="button button-small" onClick={fwCancel}>
          <StopIcon size={13} weight="fill" /> Stop
        </button>
      )}
    </div>
  );
}

function DataRow({ d, mine, action }: { d: DataInfo; mine: boolean; action?: React.ReactNode }) {
  const m = d.meta;
  return (
    <li className={`fw-data-row ${d.valid ? "" : "fw-data-bad"}`}>
      <span className="fw-data-text">
        {m ? (
          <>
            <span>
              {when(m.created)} · {m.model ?? "unknown model"}
              {mine && <span className="fw-data-tag">This pedal</span>}
            </span>
            <span className="faint" title={d.file}>
              {counts(m)} · {firmwareText(m.firmware)}
            </span>
          </>
        ) : (
          <>
            <span>{d.file}</span>
            <span className="faint">Can't be used: {d.problem}</span>
          </>
        )}
      </span>
      <span className="fw-data-actions">
        {action}
        <button className="button button-small button-quiet fw-data-reveal" onClick={() => void revealData(d.id)}>
          <FolderOpenIcon size={14} /> Show in Folder
        </button>
      </span>
    </li>
  );
}

/** What a backup laid out for older firmware leaves behind, by name and reason. */
export function LeftOut({ converted: { leftOut } }: { converted: Converted }) {
  if (leftOut.length === 0) return <p>Everything in it works with that firmware.</p>;
  const reasons = [...new Set(leftOut.map((x) => x.why))];
  return (
    <div className="fw-data-warn">
      <strong>{leftOut.length === 1 ? "One thing doesn't go back" : `${leftOut.length} things don't go back`}</strong>
      <ul className="fw-data-left">
        {reasons.map((why) => (
          <li key={why}>
            {leftOut
              .filter((x) => x.why === why)
              .map((x) => (x.what === "Fitted filter" ? `Fitted filter of ${x.name}` : /^(NAM|IR) \d/.test(x.name) ? x.name : `${x.name} (${x.what.toLowerCase()})`))
              .join(", ")}
            : {why}.
          </li>
        ))}
      </ul>
      <p>They stay in the backup.</p>
    </div>
  );
}

/** After a restore and the restart. */
const BACK = "The backup is on the pedal again.";

/** Choose a data backup, check it against the pedal, put it back. `path`: start with this file. */
export function RestorePanel({ path: initial, onClose }: { path?: string; onClose?: () => void }) {
  const list = useData((s) => s.list);
  const mine = useData((s) => s.mine);
  const busy = useFw((s) => s.busy != null);
  const restartNeeded = useFw((s) => s.restartNeeded);
  const blocked = useDataBlocked(67);
  const [path, setPath] = useState<string | null>(initial ?? null);
  const [check, setCheck] = useState<DataCheck | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [checking, setChecking] = useState(false);
  const [confirm, setConfirm] = useState(false);
  const [started, setStarted] = useState(false);
  // (written, and the pedal was switched off and on since)
  const [written, setWritten] = useState(false);
  useEffect(() => {
    if (started && restartNeeded) setWritten(true);
  }, [started, restartNeeded]);
  const back = started && written && !restartNeeded && !busy;
  useAnnounce(back ? BACK : null);
  useEffect(() => {
    setCheck(null);
    setProblem(null);
    setConfirm(false);
    if (!path) return;
    let live = true;
    setChecking(true);
    checkData(path)
      .then((c) => live && setCheck(c))
      .catch((e) => live && setProblem(String(e)))
      .finally(() => live && setChecking(false));
    return () => {
      live = false;
    };
  }, [path]);
  const choose = async () => {
    const p = await open({ title: "Choose a Data Backup", multiple: false, directory: false, filters: [{ name: "Open Stomp data", extensions: ["osdata"] }] });
    if (typeof p === "string") setPath(p);
  };
  if (started) {
    return (
      <div className="fw-data-panel">
        <DataActivity />
        <RestartBanner />
        {back && <p className="fw-tone-good">{BACK}</p>}
        {!busy && (
          <div className="settings-buttons">
            {!restartNeeded && !back && (
              <button className="button" onClick={() => setStarted(false)}>
                Back
              </button>
            )}
            {onClose && (
              <button className="button" onClick={onClose}>
                Close
              </button>
            )}
          </div>
        )}
      </div>
    );
  }
  if (!path) {
    const valid = list.filter((d) => d.valid);
    return (
      <div className="fw-data-panel">
        <p>Choose the data backup to put back on the pedal.</p>
        {valid.length === 0 ? (
          <p className="faint">No data backups in the Data folder.</p>
        ) : (
          <ul className="fw-data-list">
            {valid.map((d) => (
              <DataRow
                key={d.id}
                d={d}
                mine={!!mine?.includes(d.id)}
                action={
                  <button className="button button-small" onClick={() => setPath(d.path)}>
                    Use This
                  </button>
                }
              />
            ))}
          </ul>
        )}
        <div className="settings-buttons">
          <button className="button" onClick={() => void choose()}>
            Choose File…
          </button>
          {onClose && (
            <button className="button button-quiet" onClick={onClose}>
              Cancel
            </button>
          )}
        </div>
      </div>
    );
  }
  const m = check?.meta;
  const otherModel = check?.sameModel === false;
  const otherUnit = !otherModel && check?.sameUnit === false;
  const needConfirm = otherModel || otherUnit || check?.sameUnit == null;
  const why = check?.blocked ?? blocked;
  return (
    <div className="fw-data-panel">
      {checking && <p className="faint">Checking the file…</p>}
      {problem && (
        <div className="fw-data-warn fw-data-danger">
          <strong>This file can't be put back</strong>
          <p>{problem}</p>
        </div>
      )}
      {m && check && (
        <>
          <div className="fw-data-summary">
            <div className="info-row">
              <span>File</span>
              <span>{check.file}</span>
            </div>
            <div className="info-row">
              <span>Made</span>
              <span>{when(m.created)}</span>
            </div>
            <div className="info-row">
              <span>Pedal</span>
              <span>
                {m.model ?? "unknown model"}, {firmwareText(m.firmware)}
              </span>
            </div>
            <div className="info-row">
              <span>Holds</span>
              <span>{counts(m)}</span>
            </div>
          </div>
          <p>
            This replaces all of the pedal's NAM and IR slots, presets and settings{holdsEffects(m) ? ", and its installed effects and shells," : ""} with the backup's. Blocks that
            are already the same are left alone. Afterwards the pedal must be switched off and on.
          </p>
          {check.note && <p>{check.note}</p>}
          {check.converted && <LeftOut converted={check.converted} />}
          {otherModel && (
            <div className="fw-data-warn fw-data-danger">
              <strong>This backup is from a different model</strong>
              <p>
                It was read from a {m.model ?? "pedal of another model"}; this pedal is not one. Its settings and presets were made for that model. Put it back only if
                you are sure.
              </p>
            </div>
          )}
          {otherUnit && (
            <div className="fw-data-warn">
              <strong>This backup was made on another pedal</strong>
              <p>It is the same model, but not this unit. Its data will replace this pedal's.</p>
            </div>
          )}
          {needConfirm && !otherModel && !otherUnit && (
            <div className="fw-data-warn">
              <p>The pedal can't say whether this backup is its own.</p>
            </div>
          )}
          {needConfirm && (
            <label className="fw-data-confirm">
              <input type="checkbox" checked={confirm} onChange={(e) => setConfirm(e.target.checked)} />
              <span>Put it on this pedal anyway.</span>
            </label>
          )}
          {why && <p className="fw-data-why">{why}</p>}
        </>
      )}
      <div className="settings-buttons">
        <button
          className="button button-primary"
          disabled={!check || !!why || busy || restartNeeded || (needConfirm && !confirm)}
          onClick={() => {
            setStarted(true);
            fwJob({ type: "dataRestore", path, allowOther: needConfirm && confirm });
          }}
        >
          Put the data back
        </button>
        <button className="button" disabled={busy} onClick={() => setPath(null)}>
          Choose Another
        </button>
        {onClose && (
          <button className="button button-quiet" disabled={busy} onClick={onClose}>
            Cancel
          </button>
        )}
      </div>
    </div>
  );
}

/** "Back Up Data": the button and why it can't be pressed. */
export function BackUpDataButton({ label = "Back Up Data" }: { label?: string }) {
  const busy = useFw((s) => s.busy != null);
  const restartNeeded = useFw((s) => s.restartNeeded);
  const blocked = useDataBlocked(66);
  return (
    <button
      className="button button-primary"
      disabled={!!blocked || busy || restartNeeded}
      title={blocked ?? (restartNeeded ? RESTART : "Read the pedal's slots, presets, settings, effects and shells into a new file in the Data folder")}
      onClick={() => fwJob({ type: "dataBackup" })}
    >
      {label}
    </button>
  );
}

/** The Status page's section. */
export function PedalData() {
  const list = useData((s) => s.list);
  const mine = useData((s) => s.mine);
  const loaded = useData((s) => s.loaded);
  const error = useData((s) => s.error);
  const connected = useFw((s) => s.connected);
  const busy = useFw((s) => s.busy != null);
  const last = useFw((s) => s.lastDataBackup);
  const blocked = useDataBlocked(66);
  // the backup being put back (from its row, or a file chosen anywhere), or null
  const [restoring, setRestoring] = useState<string | null>(null);
  const restoreBlocked = useDataBlocked(67);
  // the newest few, so the sections below stay in sight; the rest one click away
  const [all, setAll] = useState(false);
  const SHOWN = 3;
  const shown = all ? list : list.slice(0, SHOWN);
  const chooseFile = async () => {
    const p = await open({ title: "Choose a Data Backup", multiple: false, directory: false, filters: [{ name: "Open Stomp data", extensions: ["osdata"] }] });
    if (typeof p === "string") setRestoring(p);
  };
  // read the folder again when a job ends (a new backup) and when the pedal comes and goes
  useEffect(() => {
    if (!busy) void refreshData(connected && !blocked);
  }, [busy, connected, blocked, last]);
  return (
    <section className="settings-group">
      <div className="settings-group-head">
        <h3>Pedal Data</h3>
        <p>
          A copy of the pedal's NAM and IR slots, presets, settings, installed effects and shells, kept in Documents/Open Stomp/Data. Installing the original SORAN firmware erases most of it, so
          back up first and restore it when you return to Open Stomp.
        </p>
      </div>
      <RestartBanner />
      <div className="settings-buttons">
        <BackUpDataButton />
        <button className="button" disabled={busy} title="Put back a backup kept somewhere else (those listed below: Restore on their row)" onClick={() => void chooseFile()}>
          Restore from File…
        </button>
        <button className="button button-quiet" onClick={() => void openDataFolder().then(() => refreshData(connected && !blocked))}>
          <FolderOpenIcon size={15} /> Open Data Folder
        </button>
      </div>
      {blocked && <p className="faint">{blocked}</p>}
      {restoring && <RestorePanel key={restoring} path={restoring} onClose={() => setRestoring(null)} />}
      {error && <p className="fw-message fw-error">{error}</p>}
      {!loaded ? null : list.length === 0 ? (
        <p className="faint">No data backups yet.</p>
      ) : (
        <>
          <h4 className="fw-data-list-head">
            Backups on This Computer <span className="faint">{list.length}</span>
          </h4>
          <ul className="fw-data-list">
            {shown.map((d) => (
              <DataRow
                key={d.id}
                d={d}
                mine={!!mine?.includes(d.id)}
                action={
                  d.valid && (
                    <button
                      className="button button-small button-quiet fw-data-reveal"
                      disabled={busy || !!restoreBlocked}
                      title={restoreBlocked ?? "Check this backup against the pedal, then put it back"}
                      onClick={() => setRestoring(d.path)}
                    >
                      <ArrowCounterClockwiseIcon size={14} /> Restore…
                    </button>
                  )
                }
              />
            ))}
          </ul>
          {list.length > SHOWN && (
            <button className="button button-small button-quiet flush-start" aria-expanded={all} onClick={() => setAll(!all)}>
              {all ? <CaretUpIcon size={14} /> : <CaretDownIcon size={14} />} {all ? "Show Fewer" : `Show All ${list.length}`}
            </button>
          )}
        </>
      )}
    </section>
  );
}
