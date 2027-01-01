// Install firmware: an intro, then back up the pedal (or, deliberately, skip that), choose and check a file, start
// the pedal in update mode, flash. Opened from Settings › Firmware and shown instead of the editor (stock firmware) or
// the custom firmware's pages while open (install.ts keeps its state). Every check that matters runs again on the Rust
// side before anything is written (install.rs).

import { useAnnounce } from "../announce";
import { ArrowBendDownRightIcon, ArrowSquareOutIcon, ArrowsClockwiseIcon, FloppyDiskIcon, FolderOpenIcon, WarningIcon } from "@phosphor-icons/react";
import { open, save } from "@tauri-apps/plugin-dialog";
import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useRef, useState } from "react";
import { focusPage } from "../focus";
import { useFw, useFwUi } from "../fw";
import FwLoader from "./FwLoader";
import { PAGE_NAME } from "./CustomFirmware";
import { Modal } from "./Modal";
import BackLink from "./BackLink";
import { BackUpDataButton, DataActivity, LeftOut, RestartBanner, RestorePanel, useDataBlocked } from "./FwData";
import { buildOf, checkData, counts, refreshData, storageWay, useData, type Converted } from "../fwData";
import { checkRelease, downloadBeta, downloadRelease, openReleasePage, releaseName, useRelease, type Release } from "../fwRelease";
import { openLink, useStore } from "../store";
import { openSettings } from "../ui";
import {
  agree,
  backupIdOf,
  backupFitsModel,
  fwPedalModel,
  cancelBackup,
  checkSource,
  chooseBackup,
  closeInstall,
  findFirmware,
  findMatches,
  type FoundFile,
  openFirmwareFolder,
  finishIntro,
  goTo,
  makeBackupInstead,
  modelName,
  MODELS,
  noteDataBackup,
  openBackupsFolder,
  refreshBackups,
  setAck,
  skipBackup,
  startBackup,
  startFlash,
  startOver,
  useInstall,
  type BackupInfo,
  type CheckSummary,
  type DeviceStatus,
  type Step,
} from "../install";
import "./Settings.css";
import UsbAccess from "./UsbAccess";
import Progress from "./Progress";
import "./Install.css";
import { dateTime } from "../text";

const STEPS: { step: Step; label: string }[] = [
  { step: 1, label: "Backup" },
  { step: 2, label: "Firmware File" },
  { step: 3, label: "Update Mode" },
  { step: 4, label: "Install" },
];

/** The disclaimer agreed to before the first step, each time the page opens. Standard wording, not reviewed by a
 * lawyer: edit it here. */
const DISCLAIMER = {
  heading: "Install Custom Firmware at Your Own Risk",
  readFirst: "Read this before you agree. It is not the usual small print: it explains what can go wrong with your pedal and who is responsible if it does.",
  paragraphs: [
    "Open Stomp is **unofficial, community-made firmware**. It is **not made, endorsed or supported by SORAN or JME**, and installing it **may void your pedal's warranty**.",
    "Installing firmware **!replaces the software inside your pedal**. A wrong file, a power cut or an unplugged cable during the update **can leave the pedal not starting** until it is flashed again from update mode. Your presets, IRs and other data on the pedal **may be lost or changed**.",
    "If something goes wrong after installing custom firmware, **do not contact SORAN for support**: they did not make it and cannot help with it. Ask the Open Stomp project instead.",
  ],
  liability:
    "If your pedal stops working or is damaged (\"bricked\"), or its data is lost, that is your responsibility alone. Neither the Open Stomp project nor its authors or contributors are responsible for it, and none of them will repair or replace the pedal.",
  warranty:
    'THE SOFTWARE AND FIRMWARE ARE PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, INCLUDING DAMAGE TO YOUR PEDAL OR LOSS OF DATA, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR ITS USE.',
  closing: "**You are responsible for what you install. Make a backup first**: it is the only way to put back your pedal's own firmware and data.",
  accept: "I have read this and accept the risk.",
};

/** "a **key part** b" -> text with the key parts bold and underlined (for readers who skim); "**!part**" also red. */
function withBold(text: string) {
  return text.split("**").map((part, i) =>
    i % 2 ? (
      <strong key={i} className={part.startsWith("!") ? "install-key install-key-red" : "install-key"}>
        {part.replace(/^!/, "")}
      </strong>
    ) : (
      part
    ),
  );
}

/** The disclaimer: Cancel (also Escape or a click outside) closes the Install page; I Agree only once ticked. */
function Disclaimer() {
  const [accepted, setAccepted] = useState(false);
  // it starts at its top, not at Cancel: it is to be read first
  const top = useRef<HTMLHeadingElement>(null);
  useEffect(() => top.current?.focus(), []);
  return (
    <Modal title={DISCLAIMER.heading} onClose={closeInstall} className="install-disclaimer" describedBy="install-read-first" bare>
      <h2 className="install-disclaimer-head" ref={top} tabIndex={-1}>{DISCLAIMER.heading}</h2>
      <p className="install-disclaimer-read" id="install-read-first">{DISCLAIMER.readFirst}</p>
      <div className="install-disclaimer-body">
        {DISCLAIMER.paragraphs.map((p, i) => (
          <p key={i}>{withBold(p)}</p>
        ))}
        <p>
          <strong>{DISCLAIMER.liability}</strong>
        </p>
        <p className="install-disclaimer-warranty">{DISCLAIMER.warranty}</p>
        <p>{withBold(DISCLAIMER.closing)}</p>
        <label className="install-danger-check">
          <input type="checkbox" checked={accepted} onChange={(e) => setAccepted(e.target.checked)} />
          {DISCLAIMER.accept}
        </label>
      </div>
      <footer className="install-footer">
        <button className="button" onClick={closeInstall}>
          Cancel
        </button>
        <button className="button install-danger-button" disabled={!accepted} onClick={agree}>
          I Agree
        </button>
      </footer>
    </Modal>
  );
}

/** How often the backups folder is looked at while the Backup step shows (files may be put there meanwhile). */
const RESCAN_MS = 4000;

function when(iso: string) {
  const d = new Date(iso);
  return Number.isNaN(d.getTime()) ? iso : dateTime(d);
}

/** "About 3 min left", from the time the read has taken so far. */
function remaining(startedMs: number, done: number, total: number) {
  if (done < 50 || total <= 0) return "";
  const left = ((Date.now() - startedMs) * (total - done)) / done / 1000;
  return left < 60 ? "less than a minute left" : `about ${Math.ceil(left / 60)} min left`;
}

/** What the pedal connected now allows for a backup, in a sentence, and whether "Back up" can be pressed. */
function usePedal(): { text: string; canBackUp: boolean; custom: boolean } {
  const conn = useStore((s) => s.sections.conn);
  const custom = useFw((s) => s.connected);
  if (custom) {
    return {
      text: "This pedal runs the Open Stomp firmware. A backup can only be read from the stock firmware, so choose the one you made before installing it.",
      canBackUp: false,
      custom,
    };
  }
  const st = conn?.status;
  if (!conn || !st || st.kind !== "connected") {
    return {
      text: "Connect the pedal with its stock firmware over a USB cable to back it up, or choose a backup you made before.",
      canBackUp: false,
      custom,
    };
  }
  if (st.bluetooth) return { text: "The backup needs a USB cable; the pedal is connected over Bluetooth.", canBackUp: false, custom };
  if (conn.sync.total > 0 && conn.sync.done < conn.sync.total) return { text: "Wait until the pedal has been read.", canBackUp: false, custom };
  if (conn.listenOnly || !st.output) return { text: "Turn Listen only off to back up the pedal.", canBackUp: false, custom };
  if (!conn.firmware) return { text: "Wait until the pedal has said which firmware it runs.", canBackUp: false, custom };
  if (conn.firmware !== "V1.1.1") {
    return {
      text: `${conn.product ?? "The pedal"} with firmware ${conn.firmware}, over USB. Backups have been tested on SORAN's V1.1.1; on this firmware the Manager first looks for where to read, and stops if the pedal doesn't answer. It only reads: nothing on the pedal changes.`,
      canBackUp: true,
      custom,
    };
  }
  return { text: `${conn.product ?? "The pedal"} with firmware ${conn.firmware}, over USB.`, canBackUp: true, custom };
}

/** Before anything else: what this is. */
/** The page's first words: a first install on the original firmware, or (on a pedal already on Open Stomp) an update
 *  or the way back. */
function Intro() {
  const custom = useFw((s) => s.connected);
  const version = useFw((s) => s.version);
  return (
    <section className="settings-group install-intro">
      <div className="settings-group-head">
        <h3>Before You Start</h3>
      </div>
      <div className="install-risk" role="note">
        <WarningIcon size={18} weight="fill" aria-hidden />
        <p>
          <strong>There is a real risk of leaving the pedal unusable.</strong> If an install fails, or you change your mind, the pedal's update mode (which
          an install never touches) can usually put the old firmware back. That has worked on every pedal so far, but it isn't guaranteed.
        </p>
      </div>
      {custom ? (
        <ul className="install-intro-list">
          <li>
            <strong>This pedal runs Open Stomp{version ? ` ${version.replace(/ model=\d+$/, "")}` : ""}.</strong> Here you can install another Open Stomp
            version, or put the original SORAN firmware back.
          </li>
          <li>
            Every install is checked against the backup of the pedal's memory made before Open Stomp was first installed. The same backup is what puts
            the original firmware back.
          </li>
          <li>Open Stomp is made by the community and SORAN doesn't support it: for help, ask the Open Stomp project.</li>
        </ul>
      ) : (
        <ul className="install-intro-list">
          <li>
            <strong>Open Stomp replaces the original SORAN firmware.</strong> It's made by the community and SORAN doesn't support it: for help, ask
            the Open Stomp project.
          </li>
          <li>Installing it changes the pedal itself, not just this app. Your presets and settings on the pedal work differently afterwards.</li>
          <li>
            <strong>Your SORAN presets can't be moved to Open Stomp.</strong> The two firmwares store presets differently and there is no converter, so
            you'll make your sounds again. Exporting your presets first only helps if you go back to SORAN's firmware.
          </li>
          <li>First, the Manager backs up the pedal's memory. That backup is what the install is checked against, and what puts the original firmware back.</li>
        </ul>
      )}
      <footer className="install-footer">
        <button className="button" onClick={closeInstall}>
          Cancel
        </button>
        <button className="button button-primary" onClick={finishIntro}>
          I Understand, Continue
        </button>
      </footer>
    </section>
  );
}

function BackupRow({ b, chosen, mine, pedal }: { b: BackupInfo; chosen: boolean; mine: boolean; pedal: string | null }) {
  const fits = backupFitsModel(b, pedal);
  const usable = b.valid && fits;
  const [note, setNote] = useState<string | null>(null);
  const m = b.meta;
  const saveCopy = async () => {
    const path = await save({ title: "Save a Copy of the Backup", defaultPath: b.file, filters: [{ name: "Flash backup", extensions: ["bin"] }] });
    if (!path) return;
    try {
      await invoke("install_backup_export", { id: b.id, path });
      setNote(`Saved a copy to ${path}.`);
    } catch (e) {
      setNote(String(e));
    }
  };
  const details = m
    ? [when(m.date), m.firmware ? `firmware ${m.firmware}` : m.source === "imported" ? "put in the folder" : null, b.bootModel === m.model ? null : b.bootModel, b.file].filter(Boolean).join(" · ")
    : b.file;
  return (
    <li className={`install-backup ${chosen ? "install-backup-chosen" : ""} ${usable ? "" : "install-backup-invalid"}`}>
      <label className="install-backup-main">
        <input type="radio" name="install-backup" checked={chosen} disabled={!usable} onChange={() => chooseBackup(b.id)} />
        <span className="install-backup-text">
          <span>
            {m?.model ?? b.file}
            {mine && <span className="install-tag">This pedal</span>}
          </span>
          <span className="faint">{details}</span>
          {!b.valid && <span className="install-backup-problem">Can't be used: {b.problem ?? "unknown problem"}</span>}
          {b.valid && !fits && <span className="install-backup-problem">Not this pedal: the pedal connected is a {pedal}.</span>}
        </span>
      </label>
      <span className="install-backup-actions">
        <button className="button button-small button-quiet" title="Show the file in its folder" onClick={() => invoke("install_backup_reveal", { id: b.id }).catch((e) => setNote(String(e)))}>
          <FolderOpenIcon size={14} /> Show in Folder
        </button>
        {b.valid && (
          <>
            <button className="button button-small button-quiet" title="Keep a copy somewhere else" onClick={() => void saveCopy()}>
              <FloppyDiskIcon size={14} /> Save a Copy…
            </button>
          </>
        )}
      </span>
      {note && <p className="faint install-backup-note">{note}</p>}
    </li>
  );
}

/** Going on without a backup: said plainly, and three deliberate acts before it is allowed. */
function SkipPanel({ onClose }: { onClose: () => void }) {
  const [boot, setBoot] = useState<number | null>(null);
  const [understood, setUnderstood] = useState(false);
  const [typed, setTyped] = useState("");
  const ready = boot != null && understood && typed.trim() === "SKIP";
  return (
    <div className="install-danger" role="alertdialog" aria-labelledby="install-skip-title">
      <h3 id="install-skip-title">Installing Without a Backup</h3>
      <p>
        <strong>Without a backup there is no way to put back this pedal's own firmware and data.</strong> Only SORAN's official update file can go back on,
        if you have it.
      </p>
      <p>
        <strong>The safety check can't compare the file with this pedal,</strong> only with the model you choose below.
      </p>
      <p>
        <strong>If you choose the wrong model, the pedal will not start</strong> until you flash it again from update mode.
      </p>
      <p>
        <strong>A backup takes a few minutes and is strongly recommended.</strong>
      </p>
      <fieldset className="install-danger-models">
        <legend>Which pedal is it?</legend>
        {MODELS.map((m) => (
          <label key={m.boot}>
            <input type="radio" name="install-skip-model" checked={boot === m.boot} onChange={() => setBoot(m.boot)} />
            {m.name}
          </label>
        ))}
      </fieldset>
      <label className="install-danger-check">
        <input type="checkbox" checked={understood} onChange={(e) => setUnderstood(e.target.checked)} />
        I understand that I have no backup of this pedal
      </label>
      <label className="install-danger-type">
        Type SKIP to go on:
        <input type="text" value={typed} spellCheck={false} autoComplete="off" onChange={(e) => setTyped(e.target.value)} />
      </label>
      <footer className="install-footer">
        <button className="button" onClick={onClose}>
          Make a Backup Instead
        </button>
        <button className="button install-danger-button" disabled={!ready} onClick={() => boot != null && skipBackup(boot)}>
          Continue without a backup
        </button>
      </footer>
    </div>
  );
}

function BackupStep() {
  const pedal = usePedal();
  const backups = useInstall((s) => s.backups);
  const backupId = useInstall((s) => backupIdOf(s.choice));
  const job = useInstall((s) => s.backupJob);
  const matches = useInstall((s) => s.matches);
  const dir = useInstall((s) => s.dir);
  const running = job != null && (job.stage === "probing" || job.stage === "reading" || job.stage === "saving");
  const [, tick] = useState(0);
  const [skipping, setSkipping] = useState(false);

  // the time left, every few seconds
  useEffect(() => {
    if (!running) return;
    const t = setInterval(() => tick((n) => n + 1), 3000);
    return () => clearInterval(t);
  }, [running]);

  // files put in the folder show up while this step is open
  useEffect(() => {
    void refreshBackups();
    const t = setInterval(() => void refreshBackups(), RESCAN_MS);
    return () => clearInterval(t);
  }, []);

  // a pedal with the custom firmware may say which backup is its own
  useEffect(() => {
    if (pedal.custom) void findMatches();
  }, [pedal.custom, backups.length]);

  // the connected pedal's model (custom firmware, build 63 on): a backup of another model is never this pedal's; a
  // choice made for another pedal (they were swapped) is dropped
  const pedalModel = useFw((s) => (s.connected ? fwPedalModel(s.version) : null));
  useEffect(() => {
    const chosen = backups.find((b) => b.id === backupId);
    if (chosen && !backupFitsModel(chosen, pedalModel)) chooseBackup(null);
  }, [pedalModel, backupId, backups]);

  const usable = backups.filter((b) => b.valid).length;
  return (
    <section className="settings-group">
      <div className="settings-group-head">
        <h3>Back Up the Pedal</h3>
        <p>
          Before anything is written, the Manager reads a full copy of the pedal's memory (16 MB). It takes a few minutes and changes nothing on the pedal. Every check
          in the next steps is made against this copy, and it is how you put the pedal's original firmware back later. Keep it private: it holds your unit's
          identifiers.
        </p>
      </div>
      <p className={pedal.canBackUp ? "" : "faint"}>{pedal.text}</p>
      {running ? (
        <div className="install-job">
          <Progress label="Backing up the pedal" done={job.done} total={job.total} />
          <div className="install-job-line">
            <span>
              {job.text}
              {job.stage === "reading" && ` · ${remaining(job.startedMs, job.done, job.total)}`}
            </span>
            <button className="button button-small" onClick={() => void cancelBackup()}>
              Cancel
            </button>
          </div>
          <p className="faint">Leave the pedal connected and don't use it until this is done.</p>
        </div>
      ) : (
        <div className="settings-buttons">
          <button className="button button-primary" disabled={!pedal.canBackUp} onClick={() => void startBackup()}>
            Back Up This Pedal
          </button>
        </div>
      )}
      {job && !running && <p className={job.stage === "done" ? "fw-tone-good" : job.stage === "failed" ? "fw-tone-warn" : "faint"}>{job.text}</p>}

      <div className="install-subhead install-subhead-row">
        <div className="settings-group-head">
          <h3>Backups</h3>
          <p>
            {usable ? "Choose the backup of the pedal you are installing on." : "No usable backup yet."} They are kept in {dir || "the backups folder"}; a 16 MB
            backup made with another tool can be put there too.
          </p>
        </div>
        <div className="settings-buttons">
          <button className="button button-small" onClick={() => void openBackupsFolder()}>
            Open Backups Folder
          </button>
          <button className="button button-small button-quiet" title="Look at the folder again" onClick={() => void refreshBackups()}>
            <ArrowsClockwiseIcon size={14} /> Refresh
          </button>
        </div>
      </div>
      {backups.length > 0 && (
        <ul className="install-backups">
          {backups.map((b) => (
            <BackupRow key={b.id} b={b} chosen={b.id === backupId} mine={matches?.includes(b.id) ?? false} pedal={pedalModel} />
          ))}
        </ul>
      )}
      {backups.some((b) => b.valid) && !(backupId && matches?.includes(backupId)) && (
        <div className="install-same-pedal" role="note">
          <strong>Use only the backup made from this very pedal.</strong>
          <p>
            {pedalModel
              ? `The Manager knows this is a ${pedalModel}, so it hides other models' backups, but it can't tell two pedals of the same model apart`
              : "The Manager can't tell which pedal this is"}
            {" "}until the pedal runs Open Stomp build 66 or newer (then its own backup is marked <em>This pedal</em>). Another pedal's backup, even of the same
            model, makes the safety check compare the file with the wrong pedal's memory instead of this one's, and it would be the only copy you keep of a
            pedal that isn't this one.
          </p>
        </div>
      )}
      {skipping && <SkipPanel onClose={() => setSkipping(false)} />}
      <footer className="install-footer">
        {!skipping && (
          <button className="button button-small button-quiet install-skip" disabled={running} onClick={() => setSkipping(true)}>
            <ArrowBendDownRightIcon size={14} /> Skip the Backup…
          </button>
        )}
        <button className="button button-primary" disabled={!backupId || running} onClick={() => goTo(2)}>
          Next
        </button>
      </footer>
    </section>
  );
}

/** Shown on every step after the Backup one while going on without a backup. */
function NoBackupBanner() {
  const choice = useInstall((s) => s.choice);
  const busy = useInstall((s) => s.starting || s.flash?.stage === "flashing");
  if (choice?.type !== "none") return null;
  return (
    <div className="install-nobackup">
      <div>
        <strong>NO BACKUP — installing without a backup of this pedal</strong>
        <p>Checked against the model you chose: {modelName(choice.boot)}.</p>
      </div>
      <button className="button" disabled={busy} onClick={makeBackupInstead}>
        Make a Backup Instead
      </button>
    </div>
  );
}

function kindTitle(c: CheckSummary) {
  switch (c.kind) {
    case "openStomp":
      return `Open Stomp ${c.version ?? "(no version recorded)"}`;
    case "restore":
      return "The pedal's original firmware, from its backup";
    case "official":
      return "SORAN's official firmware V1.1.1";
    default:
      return c.fileName;
  }
}

/** From this build on the slots share the storage with effects and shells. */
const ALL_FROM = 195;
/** The first build a data backup can be put back on. */
const RESTORE_FROM = 67;
/** What SORAN's firmware writes over. `all`: with one storage for everything the slots are anywhere in it. */
const officialErases = (all: boolean) => (all ? "most of Open Stomp's NAM models, IRs, effects and shells, and presets 21-100" : "Open Stomp's NAM/IR slots 11-100 and presets 21-100");
/** The chosen file is Open Stomp from before the way the pedal stores things: it finds only a part of them, and can write over the rest.
 * `pooled`: the build the pedal ran while this page was open, when it stores things in a shared storage (null: it doesn't). */
function storesOlder(check: CheckSummary | null, pooled: number | null): boolean {
  const build = buildOf(check?.version ?? null);
  return !!check?.ok && check.kind === "openStomp" && build != null && storageWay(build) < storageWay(pooled);
}

/** The data backup made this session, as the Data folder lists it. */
function useSessionBackup() {
  const fwLast = useFw((s) => s.lastDataBackup);
  const pageLast = useInstall((s) => s.dataBackup);
  const list = useData((s) => s.list);
  const file = fwLast ?? pageLast;
  useEffect(() => {
    if (file) void refreshData(true);
  }, [file]);
  return { file, info: file ? list.find((d) => d.valid && d.file === file) : undefined };
}

function OlderNotice({ pooled }: { pooled: number | null }) {
  const check = useInstall((s) => s.check);
  const build = buildOf(check?.version ?? null);
  const { info } = useSessionBackup();
  const older = storesOlder(check, pooled);
  const path = older ? info?.path : undefined;
  const [report, setReport] = useState<Converted | null>(null);
  useEffect(() => {
    setReport(null);
    if (!path || build == null) return;
    let live = true;
    checkData(path, build)
      .then((c) => live && setReport(c.converted))
      .catch(() => {}); // (the restore says what's wrong with it)
    return () => {
      live = false;
    };
  }, [path, build]);
  if (!older || build == null) return null;
  return (
    <div className="install-verdict install-verdict-bad install-data-notice">
      <strong>This version is older than the pedal's, and stores things another way. Back up the pedal's data first.</strong>
      <p>
        {build < RESTORE_FROM
          ? `Models, IRs, effects and shells may be missing with it. Build ${build} can't take a data backup: it can be put back once the pedal runs build ${RESTORE_FROM} or later.`
          : "Models, IRs, effects and shells may be missing after the install. Put Your Things Back then converts the backup for this version and puts it on the pedal."}{" "}
        Presets and settings stay.
      </p>
      <BackUpNow older />
      {report && build >= RESTORE_FROM && <LeftOut converted={report} />}
    </div>
  );
}

/** Whether the data was backed up this session, and the button for it. */
function BackUpNow({ older }: { older?: boolean }) {
  const custom = useFw((s) => s.connected);
  const fwLast = useFw((s) => s.lastDataBackup);
  const pageLast = useInstall((s) => s.dataBackup);
  const last = fwLast ?? pageLast;
  const busy = useFw((s) => s.busy != null);
  const blocked = useDataBlocked(66);
  return (
    <>
      {last ? (
        <p className="install-data-done">Data backed up this session: {last}</p>
      ) : custom ? (
        <p>The data backup goes to Documents/Open Stomp/Data.{older ? "" : " It can be put back after returning to Open Stomp."}</p>
      ) : (
        <p>To back it up now, go back, start the pedal normally (not in update mode) and come to this page again.</p>
      )}
      {custom && (
        <>
          <div className="settings-buttons">
            <BackUpDataButton label={last ? "Back Up the Data Again" : "Back Up the Pedal's Data"} />
          </div>
          {blocked && <p className="faint">{blocked}</p>}
          {(busy || !last) && <DataActivity />}
        </>
      )}
    </>
  );
}

/** Before the original firmware goes on a pedal that ran Open Stomp: its data, most of which that erases. `seen`: the
 * pedal was connected with Open Stomp while this page was open. */
function DataNotice({ seen, pooled }: { seen: boolean; pooled: number | null }) {
  const check = useInstall((s) => s.check);
  const custom = useFw((s) => s.connected);
  const all = pooled != null && pooled >= ALL_FROM;
  if (!check?.ok || (check.kind !== "official" && check.kind !== "restore") || !(custom || seen)) return null;
  return (
    <div className="install-verdict install-verdict-bad install-data-notice">
      <strong>Installing the original firmware erases {officialErases(all)}. Back up the pedal's data first.</strong>
      <p>
        Open Stomp's settings{all ? " and presets 1-20" : ", presets 1-20 and NAM/IR slots 1-10"} stay: the original firmware doesn't use that part of the pedal. A data backup
        puts the rest back after returning to Open Stomp.
      </p>
      <BackUpNow />
    </div>
  );
}

/** After Open Stomp went on: when the pedal connects with it and the Data folder has a backup of this pedal. */
function PutDataBack({ older }: { older: boolean }) {
  const custom = useFw((s) => s.connected);
  const version = useFw((s) => s.version);
  const list = useData((s) => s.list);
  const mine = useData((s) => s.mine);
  const [restoring, setRestoring] = useState(false);
  useEffect(() => {
    if (custom && version) void refreshData(true);
  }, [custom, version]);
  const own = custom ? list.filter((d) => d.valid && d.meta && mine?.includes(d.id)) : [];
  const restartNeeded = useFw((s) => s.restartNeeded);
  const [pick, setPick] = useState<string | null>(null);
  const { file, info } = useSessionBackup();
  // (older firmware went on: the backup from just before goes back once)
  const [back, setBack] = useState(false);
  useEffect(() => {
    if (restartNeeded) setBack(true);
  }, [restartNeeded]);
  if (restoring) return <RestorePanel path={pick ?? own[0]?.path} onClose={() => setRestoring(false)} />;
  if (restartNeeded) return <RestartBanner />;
  if (older && back) return null;
  if (older && file && (!custom || info))
    return (
      <div className="install-verdict">
        <strong>Put your things back</strong>
        <p>
          {custom
            ? "The backup from before the install is converted for this version. You see what doesn't fit before anything is written."
            : "Turn the pedal off and on. When it is connected again, you can put the backup from before the install back here."}
        </p>
        {custom && info && (
          <div className="settings-buttons">
            <button
              className="button button-primary"
              onClick={() => {
                setPick(info.path);
                setRestoring(true);
              }}
            >
              Put Your Things Back
            </button>
          </div>
        )}
      </div>
    );
  if (!own[0]?.meta) return null;
  // a backup made after returning (slots 11+ already gone) is the newest: point out an older one that holds more
  const size = (d: (typeof own)[number]) => (d.meta ? d.meta.summary.nam.length + d.meta.summary.ir.length + d.meta.summary.presets.length : 0);
  const fuller = own.slice(1).find((d) => size(d) > size(own[0]));
  return (
    <div className="install-verdict">
      <strong>Put your data back</strong>
      <p>
        The Data folder has a backup of this pedal's data from {when(own[0].meta.created)}: {counts(own[0].meta)}.
      </p>
      {fuller?.meta && (
        <p>
          An older one, from {when(fuller.meta.created)}, holds more: {counts(fuller.meta)}. If the newest was made after the original firmware went on,
          that older one is the one to put back.
        </p>
      )}
      <div className="settings-buttons">
        <button
          className="button button-primary"
          onClick={() => {
            setPick(null);
            setRestoring(true);
          }}
        >
          Put the Newest Back
        </button>
        {fuller && (
          <button
            className="button"
            onClick={() => {
              setPick(fuller.path);
              setRestoring(true);
            }}
          >
            Put the Older One Back
          </button>
        )}
      </div>
    </div>
  );
}

/** What a screen reader is told on this page: the backup, the file's check, the pedal, the install and how they ended
 * (never their counters). */
function useInstallNews(bluetooth: boolean) {
  const step = useInstall((s) => s.step);
  const job = useInstall((s) => s.backupJob);
  const check = useInstall((s) => (s.checking ? null : s.check));
  const flash = useInstall((s) => s.flash);
  const error = useInstall((s) => s.error);
  const device = useInstall((s) => s.device);
  const running = job != null && (job.stage === "probing" || job.stage === "reading" || job.stage === "saving");
  useAnnounce(job && (running ? "Backing up the pedal" : job.text), job?.stage === "failed");
  useAnnounce(check && (check.ok ? `Passed every check: ${kindTitle(check)}` : `This file can't be installed on this pedal. ${check.failures.join(" ")}`), check?.ok === false);
  useAnnounce(step >= 3 && !flash ? deviceText(device).text : null);
  useAnnounce(
    flash && (flash.stage === "flashing" ? "Installing. Don't unplug the cable or turn the pedal off" : flash.stage === "done" ? `Installed. ${flash.text}` : `The update did not finish. ${flash.text} ${flash.recovery ?? ""}`),
    flash?.stage === "failed",
  );
  useAnnounce(error, true);
  useAnnounce(bluetooth ? "Connect the pedal with a USB cable. Installing firmware isn't possible over Bluetooth" : null, true);
}

function CheckResult({ c }: { c: CheckSummary }) {
  const noBackupNote = c.noBackup ? c.notes[0] : null;
  if (!c.ok) {
    return (
      <div className="install-verdict install-verdict-bad">
        <strong>This file can't be installed on this pedal</strong>
        {noBackupNote && <p className="install-nobackup-note">{noBackupNote}</p>}
        <ul>
          {c.failures.map((f, i) => (
            <li key={i}>{f}</li>
          ))}
        </ul>
        <p className="faint">Nothing was sent to the pedal. Choose another file.</p>
      </div>
    );
  }
  return (
    <div className="install-verdict install-verdict-good">
      <strong>Passed every check: {kindTitle(c)}</strong>
      {noBackupNote && <p className="install-nobackup-note">{noBackupNote}</p>}
      <p className="faint">
        {c.fileName} · {(c.fileSize / 1024).toFixed(0)} KB{c.bootModel ? ` · for ${c.bootModel}` : ""}
      </p>
      {!c.noBackup && (
        <div>
          <p>What changes on the pedal:</p>
          <ul className="install-changes">
            {c.changes.length ? (
              c.changes.map((ch, i) => (
                <li key={i}>
                  <span>{ch.region}</span>
                  <span className="faint">
                    {ch.from}–{ch.to}
                  </span>
                </li>
              ))
            ) : (
              <li>Nothing but the version page.</li>
            )}
          </ul>
        </div>
      )}
      <details>
        <summary className="faint">Details of the check</summary>
        <ul className="install-notes">
          {c.notes.map((n, i) => (
            <li key={i}>{n}</li>
          ))}
        </ul>
      </details>
    </div>
  );
}

/** The newest Open Stomp release (fwRelease.ts): downloaded into the Firmware folder while this page is open, then
 *  listed with the other files. It is only downloaded: choosing and installing it are the steps below. */
function NewestRelease({ onSaved }: { onSaved: () => void }) {
  const r = useRelease((s) => s.release);
  const checking = useRelease((s) => s.checking);
  const downloading = useRelease((s) => s.downloading);
  const downloaded = useRelease((s) => s.downloaded);
  const error = useRelease((s) => s.error);
  useEffect(() => {
    if (r?.supported && !downloaded) void downloadRelease();
  }, [r, downloaded]);
  // (also when the top bar started the download): list the folder again once the file is there
  useEffect(() => {
    if (downloaded) onSaved();
  }, [downloaded, onSaved]);
  const retry = () => void checkRelease().then(downloadRelease);
  const notes = r && (
    <button className="button button-small button-quiet" onClick={() => void openReleasePage(r.url)}>
      <ArrowSquareOutIcon size={14} /> Release Notes
    </button>
  );
  let text: string;
  let bad = false;
  if (!r) {
    if (checking) text = "Looking for the newest Open Stomp release…";
    else if (error) [text, bad] = [`Couldn't look up the newest Open Stomp release: ${error}.`, true];
    else return null;
  } else if (!r.supported) {
    [text, bad] = [`Open Stomp ${releaseName(r)} is out, but it needs Open Stomp Manager ${r.minManager} or newer: update the Manager first.`, true];
  } else if (downloading) text = `Downloading Open Stomp ${releaseName(r)}, the newest release…`;
  else if (downloaded) text = `Open Stomp ${releaseName(r)}, the newest release, is in the Firmware folder (marked below).`;
  else if (error) [text, bad] = [`Couldn't download Open Stomp ${releaseName(r)}: ${error}.`, true];
  else text = `Open Stomp ${releaseName(r)} is the newest release.`;
  if (r?.supported && r.behind) text += ` ${behindNote(r)}`;
  return (
    <div className={`install-release ${bad ? "install-release-bad" : ""}`}>
      <span>{text}</span>
      <span className="settings-buttons">
        {notes}
        {bad && (
          <button className="button button-small" disabled={checking || downloading} onClick={retry}>
            Try Again
          </button>
        )}
      </span>
    </div>
  );
}

/** Firmware made for a newer Manager than this one: it installs, but some of it may not show here. */
const behindNote = (r: Release) =>
  `It's made for Open Stomp Manager ${r.recommendedManager}: some of its features may not show or work until you update the Manager.`;

/** The newest beta, when it's newer than the stable release: downloaded into the Firmware folder only when asked. */
function NewestBeta({ onSaved }: { onSaved: () => void }) {
  const r = useRelease((s) => s.beta);
  const downloading = useRelease((s) => s.betaDownloading);
  const downloaded = useRelease((s) => s.betaDownloaded);
  const error = useRelease((s) => s.betaError);
  useEffect(() => {
    if (downloaded) onSaved();
  }, [downloaded, onSaved]);
  if (!r) return null;
  let text: string;
  let bad = false;
  if (!r.supported) {
    [text, bad] = [`Open Stomp ${releaseName(r)}, a beta, needs Open Stomp Manager ${r.minManager} or newer: update the Manager first.`, true];
  } else if (downloading) text = `Downloading Open Stomp ${releaseName(r)}, the newest beta…`;
  else if (downloaded) text = `Open Stomp ${releaseName(r)}, the newest beta, is in the Firmware folder (marked below).`;
  else if (error) [text, bad] = [`Couldn't download Open Stomp ${releaseName(r)}: ${error}.`, true];
  else text = `Open Stomp ${releaseName(r)} is a beta: new features for testing, which may have bugs. You can go back to the stable release any time.`;
  if (r.supported && r.behind) text += ` ${behindNote(r)}`;
  return (
    <div className={`install-release install-release-beta ${bad ? "install-release-bad" : ""}`}>
      <span>{text}</span>
      <span className="settings-buttons">
        <button className="button button-small button-quiet" onClick={() => void openReleasePage(r.url)}>
          <ArrowSquareOutIcon size={14} /> Release Notes
        </button>
        {r.supported && !downloaded && (
          <button className="button button-small" disabled={downloading} onClick={() => void downloadBeta()}>
            {error ? "Try Again" : "Download the Beta"}
          </button>
        )}
      </span>
    </div>
  );
}

function FileStep({ seen, pooled }: { seen: boolean; pooled: number | null }) {
  const backups = useInstall((s) => s.backups);
  const choice = useInstall((s) => s.choice);
  const check = useInstall((s) => s.check);
  const checking = useInstall((s) => s.checking);
  const b = choice?.type === "backup" ? backups.find((x) => x.id === choice.id) : undefined;
  const none = choice?.type === "none";
  const source = useInstall((s) => s.source);
  const [found, setFound] = useState<FoundFile[] | null>(null);
  const look = useCallback(() => {
    findFirmware()
      .then(setFound)
      .catch(() => setFound([]));
  }, []);
  useEffect(look, [look]);
  const newest = useRelease((s) => s.downloaded);
  const newestBeta = useRelease((s) => s.betaDownloaded);
  const pick = async () => {
    const path = await open({ title: "Choose a Firmware File", multiple: false, directory: false, filters: [{ name: "Update file", extensions: ["bin"] }] });
    if (typeof path === "string") void checkSource({ type: "file", path });
  };
  const inUse = source?.type === "file" ? source.path : null;
  // the model the chosen backup (or the no-backup choice) is: files laid out for the other model can't pass
  const pedalModel = none ? (MODELS.find((m) => choice?.type === "none" && m.boot === choice.boot)?.name ?? null) : (b?.bootModel ?? null);
  const fits = (f: FoundFile) => !pedalModel || !f.model || f.model === pedalModel;
  const listed = found ? [...found].sort((x, y) => Number(fits(y)) - Number(fits(x))) : null;
  return (
    <section className="settings-group">
      <div className="settings-group-head">
        <h3>Choose the Firmware</h3>
        {none ? (
          <p>
            Without a backup the file is checked against the model you chose only. Open Stomp files for that model and SORAN's official file can be installed;
            nothing else.
          </p>
        ) : (
          <p>
            The file is checked against the backup{b?.meta ? ` (${b.meta.model}, ${when(b.meta.date)})` : ""}: the Manager works out exactly what the pedal's memory
            will hold afterwards and refuses anything that would touch the parts the pedal needs to start or to be updated again.
          </p>
        )}
      </div>
      <div className="install-subhead install-subhead-row">
        <div className="settings-group-head">
          <h3>Firmware Files Found</h3>
          <p>In the Firmware folder (Documents/Open Stomp/Firmware) and in Downloads. Put a file in either and press Refresh.</p>
        </div>
        <div className="settings-buttons">
          <button className="button button-small" onClick={() => void openFirmwareFolder().then(look)}>
            Open Firmware Folder
          </button>
          <button className="button button-small button-quiet" title="Look in the folders again" onClick={look}>
            <ArrowsClockwiseIcon size={14} /> Refresh
          </button>
        </div>
      </div>
      <NewestRelease onSaved={look} />
      <NewestBeta onSaved={look} />
      {listed === null ? (
        <p className="faint">Looking…</p>
      ) : listed.length === 0 ? (
        <p className="faint">No firmware files there yet.</p>
      ) : (
        <ul className="install-backups">
          {listed.map((f) => (
            <li key={f.path} className={`install-backup ${f.path === inUse ? "install-backup-chosen" : ""} ${fits(f) ? "" : "install-backup-invalid"}`}>
              <span className="install-backup-text">
                <span>
                  {f.what}
                  {f.path === newest && <span className="install-release-tag">newest release</span>}
                  {f.path === newestBeta && <span className="install-release-tag install-release-tag-beta">beta</span>}
                </span>
                {!fits(f) && <span className="install-backup-problem">Not for this pedal: this file is for the {f.model}.</span>}
                <span className="faint">
                  {[f.official ? null : f.model ? `for the ${f.model}` : null, f.name, f.folder, when(new Date(f.modifiedMs).toISOString())]
                    .filter(Boolean)
                    .join(" · ")}
                </span>
              </span>
              <span className="install-backup-actions">
                <button className="button button-small" disabled={checking || !choice} onClick={() => void checkSource({ type: "file", path: f.path })}>
                  {f.path === inUse ? "Check Again" : "Use This File"}
                </button>
              </span>
            </li>
          ))}
        </ul>
      )}
      <div className="settings-buttons">
        <button className="button" disabled={checking || !choice} onClick={() => void pick()}>
          Choose Another File…
        </button>
        {!none && (
          <button
            className="button"
            disabled={checking || !b}
            title="Put back everything the original firmware uses, exactly as it is in the backup chosen"
            onClick={() => void checkSource({ type: "restore" })}
          >
            Restore the Original Firmware
          </button>
        )}
      </div>
      {!none && (
        <p className="faint">
          Restore puts back everything the original firmware uses exactly as it is in the backup chosen, including the pedal's own original NAM and IR
          slots, which SORAN's file doesn't bring back. It takes about a minute, like SORAN's file.
        </p>
      )}
      {checking && (
        <div className="install-job">
          <Progress label="Checking the file" />
          <p className="faint">{none ? "Checking the file…" : "Checking the file against the backup…"}</p>
        </div>
      )}
      {check && !checking && <CheckResult c={check} />}
      {check && !checking && <DataNotice seen={seen} pooled={pooled} />}
      {check && !checking && <OlderNotice pooled={pooled} />}
      <footer className="install-footer">
        <button className="button" onClick={() => (none ? makeBackupInstead() : goTo(1))}>
          Back
        </button>
        <button className="button button-primary" disabled={!check?.ok || checking} onClick={() => goTo(3)}>
          Next
        </button>
      </footer>
    </section>
  );
}

function deviceText(d: DeviceStatus): { tone: "good" | "warn" | "dim"; text: string } {
  switch (d.state) {
    case "idle":
      return { tone: "dim", text: "Not looking for the pedal yet." };
    case "none":
      return { tone: "dim", text: "Waiting for the pedal in update mode…" };
    case "one":
      return { tone: "good", text: `The pedal is in update mode${d.loader ? ` (update loader ${d.loader})` : ""}.` };
    case "several":
      return { tone: "warn", text: `${d.count} pedals are in update mode. Connect just the one you are installing on.` };
    case "denied":
    case "error":
      return { tone: "warn", text: d.text };
    case "busy":
      return { tone: "dim", text: "The pedal is being written." };
  }
}

function DeviceLine() {
  const device = useInstall((s) => s.device);
  const { tone, text } = deviceText(device);
  return (
    <>
      <div className={`install-device install-device-${tone}`}>
        <span className="install-dot" />
        <span className="install-device-text">{text}</span>
      </div>
      {device.state === "denied" && <UsbAccess what="the pedal in update mode" />}
    </>
  );
}

function UpdateModeStep() {
  const device = useInstall((s) => s.device);
  return (
    <section className="settings-group">
      <div className="settings-group-head">
        <h3>Start the Pedal in Update Mode</h3>
        <p>Update mode is built into the pedal and is never written by an update, so it should still be there to come back to. The USB cable has to be plugged in when the pedal turns on: on the Dual Stomp and the Tiny Stomp, turning on from the battery alone starts Open Stomp instead.</p>
      </div>
      <ol className="install-howto">
        <li>Keep the pedal connected to this computer with the USB cable.</li>
        <li>Turn the pedal off.</li>
        <li>Hold both footswitches down, then turn the pedal on. Keep holding them for a second or two after it is on.</li>
      </ol>
      <DeviceLine />
      <footer className="install-footer">
        <button className="button" onClick={() => goTo(2)}>
          Back
        </button>
        <button className="button button-primary" disabled={device.state !== "one"} onClick={() => goTo(4)}>
          Next
        </button>
      </footer>
    </section>
  );
}

function FlashStep({ seen, pooled }: { seen: boolean; pooled: number | null }) {
  const check = useInstall((s) => s.check);
  const backups = useInstall((s) => s.backups);
  const choice = useInstall((s) => s.choice);
  const device = useInstall((s) => s.device);
  const ack = useInstall((s) => s.ack);
  const flash = useInstall((s) => s.flash);
  const starting = useInstall((s) => s.starting);
  const b = choice?.type === "backup" ? backups.find((x) => x.id === choice.id) : undefined;
  const flashing = starting || flash?.stage === "flashing";
  const custom = useFw((s) => s.connected);
  const fwLast = useFw((s) => s.lastDataBackup);
  const pageLast = useInstall((s) => s.dataBackup);
  const lastData = fwLast ?? pageLast;
  const [noData, setNoData] = useState(false);
  // (as DataNotice: the original firmware over a pedal that ran Open Stomp, and no data backup this session)
  const older = storesOlder(check, pooled);
  const dataAtRisk = !!check?.ok && (older || ((check.kind === "official" || check.kind === "restore") && (custom || seen))) && !lastData;
  if (!check?.ok || !choice) return null;
  return (
    <section className="settings-group">
      <div className="settings-group-head">
        <h3>Install</h3>
        <p>The file is checked once more{choice.type === "backup" ? " against the backup" : ""}, then written to the pedal.</p>
      </div>
      <div className="install-summary">
        <div className="info-row">
          <span>Firmware</span>
          <span>{kindTitle(check)}</span>
        </div>
        <div className="info-row">
          <span>File</span>
          <span>{check.fileName}</span>
        </div>
        <div className="info-row">
          <span>Backup</span>
          {choice.type === "none" ? (
            <span className="install-nobackup-note">None. Checked for {modelName(choice.boot)} only.</span>
          ) : (
            <span>{b?.meta ? `${b.meta.model}, ${when(b.meta.date)}` : choice.id}</span>
          )}
        </div>
        <div className="info-row">
          <span>Pedal</span>
          <span>{deviceText(device).text}</span>
        </div>
      </div>
      {flash?.stage === "done" ? (
        <div className="install-verdict install-verdict-good">
          <strong>Installed</strong>
          <p>{flash.text}</p>
          {check.kind === "openStomp" && <PutDataBack older={older && (buildOf(check.version) ?? 0) >= RESTORE_FROM} />}
          <div className="settings-buttons">
            <button className="button" onClick={startOver}>
              Install Another File
            </button>
            <button className="button" onClick={closeInstall}>
              Close
            </button>
          </div>
        </div>
      ) : flash?.stage === "failed" ? (
        <div className="install-verdict install-verdict-bad">
          <strong>The update did not finish</strong>
          <p>{flash.text}</p>
          {flash.recovery && <p className="install-recovery">{flash.recovery}</p>}
          <div className="settings-buttons">
            <button className="button" disabled={device.state !== "one" || !ack} onClick={() => void startFlash()}>
              Try Again
            </button>
          </div>
        </div>
      ) : flashing ? (
        <div className="install-job">
          <Progress label="Installing" done={flash?.done ?? 0} total={flash?.total ?? 0} />
          <p>{flash?.text ?? "Checking and opening the pedal…"}</p>
          <p className="faint">
            Don't unplug the cable or turn the pedal off until this says it is done. An Open Stomp update takes a few
            seconds; the original firmware about a minute.
          </p>
        </div>
      ) : (
        <>
          <DataNotice seen={seen} pooled={pooled} />
          {older && <OlderNotice pooled={pooled} />}
          {dataAtRisk && (
            <label className="install-ack">
              <input type="checkbox" checked={noData} onChange={(e) => setNoData(e.target.checked)} />
              <span>
                Go on without backing up the data: {older ? "models, IRs, effects and shells may be lost" : `${officialErases(pooled != null && pooled >= ALL_FROM)} are lost`}.
              </span>
            </label>
          )}
          <label className="install-ack">
            <input type="checkbox" checked={ack} onChange={(e) => setAck(e.target.checked)} />
            <span>
              I've read this. The pedal stays connected and switched on until the Manager says the update is done. If it stops part way, the pedal is not lost:
              update mode still works and the update can be sent again.
            </span>
          </label>
          <footer className="install-footer">
            <button className="button" onClick={() => goTo(3)}>
              Back
            </button>
            <button className="button button-primary" disabled={!ack || (dataAtRisk && !noData) || device.state !== "one"} onClick={() => void startFlash()}>
              Install
            </button>
          </footer>
        </>
      )}
    </section>
  );
}

/** The browser build (web/) only: installing from a page hasn't been tried on real pedals. On every step. */
function WebWarning() {
  return (
    <div className="install-risk" role="note">
      <WarningIcon size={20} weight="fill" aria-hidden />
      <div>
        <strong>Installing from the browser is untested and not recommended</strong>
        <p>Use the desktop app to install firmware. If an install from here stops part way, the pedal won't start normally until firmware is installed again from update mode.</p>
        <div className="settings-buttons">
          <button className="button button-small" onClick={() => openLink("https://open-stomp.dev/download")}>
            <ArrowSquareOutIcon size={15} /> Get the Desktop App
          </button>
        </div>
      </div>
    </div>
  );
}

export default function Install() {
  const introDone = useInstall((s) => s.introDone);
  const agreed = useInstall((s) => s.agreed);
  const step = useInstall((s) => s.step);
  const choice = useInstall((s) => s.choice);
  const check = useInstall((s) => s.check);
  const device = useInstall((s) => s.device);
  const error = useInstall((s) => s.error);
  const flash = useInstall((s) => s.flash);
  const starting = useInstall((s) => s.starting);
  const busy = starting || flash?.stage === "flashing";
  // where Back goes: the page under this one
  const fwOn = useFw((s) => s.connected);
  const fwTab = useFwUi((u) => u.tab);
  const fromSettings = useInstall((s) => s.fromSettings);
  // the pedal ran Open Stomp while this page was open (it is in update mode by the last step)
  const custom = useFw((s) => s.connected);
  const [seen, setSeen] = useState(false);
  // (as `seen`: in update mode the pedal doesn't say any more)
  const runs = useFw((s) => {
    const build = buildOf(s.version) ?? 0;
    const own = (s.fxStore?.used ?? 0) + (s.shells?.list.filter((x) => !x.factory).length ?? 0);
    return s.connected && (build >= ALL_FROM || (storageWay(build) > 0 && own > 0)) ? build : null;
  });
  const [pooled, setPooled] = useState<number | null>(null);
  useEffect(() => {
    // (the newest: afterwards an older one may be on the pedal)
    if (runs != null) setPooled((p) => Math.max(p ?? 0, runs));
  }, [runs]);
  useEffect(() => {
    if (custom) setSeen(true);
  }, [custom]);
  // a data backup made with the page open is remembered by the page: the pedal's connection, and the firmware
  // state with it, goes when it restarts in update mode
  const fwLastData = useFw((s) => s.lastDataBackup);
  useEffect(() => noteDataBackup(fwLastData), [fwLastData]);
  // a pedal connected over Bluetooth: the page stays closed until it is on a USB cable (backups, data and the update
  // itself all need USB), unless an install is already under way (the pedal is in update mode by then)
  const fwBle = useFw((s) => s.connected && s.transport === "bluetooth");
  const stockBle = useStore((s) => {
    const st = s.sections.conn?.status;
    return st?.kind === "connected" && st.bluetooth;
  });
  const bluetooth = (fwBle || stockBle) && !busy && flash == null && step < 3;
  useInstallNews(bluetooth);
  // the page opens where a button or a dialog was: start at its heading
  useEffect(focusPage, []);
  const reachable = (n: Step) =>
    !busy && (n === 1 || (n === 2 && !!choice) || (n === 3 && !!check?.ok) || (n === 4 && !!check?.ok && (device.state === "one" || flash != null)));
  return (
    <div className="fw-page install">
      <BackLink
        label={fromSettings ? "Back to App Settings" : fwOn ? `Back to ${PAGE_NAME[fwTab]}` : "Back"}
        disabled={busy}
        title={busy ? "Wait until the pedal has been written" : undefined}
        onClick={() => {
          closeInstall();
          if (fromSettings) openSettings("pedal");
        }}
      />
      <header className="fw-head">
        <div>
          <h2 className="fw-title">Install Firmware</h2>
          <p className="fw-sub">Put the Open Stomp firmware on the pedal, or put the original SORAN firmware back.</p>
        </div>
      </header>
      {import.meta.env.VITE_WEB && <WebWarning />}
      {bluetooth ? (
        <section className="install-bluetooth">
          <h3>Connect the Pedal With a USB Cable</h3>
          <p>
            The pedal is connected over <strong>Bluetooth</strong>. Installing firmware needs a <strong>USB cable</strong>: the backup, the pedal data and the
            update itself all go over USB, and a wireless link must never be what the pedal is being written through.
          </p>
          <p>Disconnect Bluetooth, plug the pedal into this computer with a USB cable, and connect over USB. This page opens once it is.</p>
        </section>
      ) : !introDone ? (
        <Intro />
      ) : !agreed ? (
        <Disclaimer />
      ) : (
        <>
          <nav className="install-steps" aria-label="Steps">
            {STEPS.map((s) => (
              <button key={s.step} className="install-step" aria-current={step === s.step ? "step" : undefined} disabled={!reachable(s.step) && step !== s.step} onClick={() => goTo(s.step)}>
                <span className="install-step-n">{s.step}</span>
                {s.label}
              </button>
            ))}
          </nav>
          <FwLoader onlyBad />
          {step > 1 && <NoBackupBanner />}
          {error && <p className="fw-message fw-error">{error}</p>}
          {step === 1 ? <BackupStep /> : step === 2 ? <FileStep seen={seen} pooled={pooled} /> : step === 3 ? <UpdateModeStep /> : <FlashStep seen={seen} pooled={pooled} />}
        </>
      )}
    </div>
  );
}
