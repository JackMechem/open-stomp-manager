// Install firmware: the Rust side (src-tauri/src/install.rs) reads backups, checks files, watches for the pedal in
// update mode and flashes; it emits `install-backup`, `install-device` and `install-flash`. This module keeps the
// page's state (which backup, which file, the check) outside React, so it survives the pedal switching between the
// stock firmware, update mode and the custom firmware while the page is open.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useSyncExternalStore } from "react";

/** A backup's sidecar (install.rs `BackupMeta`). */
export interface BackupMeta {
  model: string;
  product: string | null;
  /** Unknown for a file put in the folder. */
  firmware: string | null;
  unit: string | null;
  boot: string | null;
  size: number;
  sha256: string;
  crc32: string;
  date: string;
  app: string | null;
  /** "manager": read by this app; "imported": a file put in the folder (older tools). */
  source: string;
}

/** A .bin in the backups folder: usable, or listed with the reason it isn't. */
export interface BackupInfo {
  id: string;
  file: string;
  path: string;
  valid: boolean;
  problem: string | null;
  meta: BackupMeta | null;
  bootModel: string | null;
}

/** What the file is checked against (install.rs `BackupChoice`). */
export type BackupChoice = { type: "backup"; id: string } | { type: "none"; boot: number };

/** The two models, by where their boot program copies the app from. */
export const MODELS: { boot: number; name: string }[] = [
  { boot: 0x60040000, name: "Dual Stomp / Dual Stomp Lite" },
  { boot: 0x60080000, name: "Tiny Stomp" },
];

export interface BackupJob {
  stage: "probing" | "reading" | "saving" | "done" | "failed" | "cancelled";
  done: number;
  total: number;
  text: string;
  backup: BackupInfo | null;
  startedMs: number;
}

export type DeviceStatus =
  | { state: "idle" }
  | { state: "none" }
  | { state: "one"; loader: string | null }
  | { state: "several"; count: number }
  | { state: "denied"; text: string }
  | { state: "error"; text: string }
  | { state: "busy" };

export interface FlashJob {
  stage: "flashing" | "done" | "failed";
  done: number;
  total: number;
  text: string;
  recovery: string | null;
}

/** Where the file comes from (install.rs `Source`). */
export type Source = { type: "file"; path: string } | { type: "restore" };

/** An update file found in the Firmware folder or Downloads (install_find_firmware). */
export interface FoundFile {
  path: string;
  name: string;
  folder: string;
  size: number;
  modifiedMs: number;
  what: string;
  /** The model it is laid out for; null: every model (the official file) or unknown. */
  model: string | null;
  official: boolean;
}

export function findFirmware(): Promise<FoundFile[]> {
  return invoke<FoundFile[]>("install_find_firmware");
}

export function openFirmwareFolder(): Promise<void> {
  return invoke<void>("install_open_firmware_folder");
}

export interface CheckSummary {
  ok: boolean;
  kind: "openStomp" | "official" | "restore" | "unknown";
  failures: string[];
  notes: string[];
  version: string | null;
  changes: { from: string; to: string; region: string }[];
  boot: string | null;
  bootModel: string | null;
  fileName: string;
  fileSize: number;
  sha256: string;
  /** The backup checked against; null without one. */
  backup: string | null;
  noBackup: boolean;
  token: string;
}

export type Step = 1 | 2 | 3 | 4;

interface InstallState {
  open: boolean;
  /** Opened from App Settings (its back link goes there again), or from the app (the top bar's update notice). */
  fromSettings: boolean;
  /** The intro was read ("I know what this is"), and the disclaimer agreed to: each once per opening of the page. */
  introDone: boolean;
  agreed: boolean;
  step: Step;
  backups: BackupInfo[];
  /** A backup, or no backup and the model; null: not chosen yet. */
  choice: BackupChoice | null;
  source: Source | null;
  check: CheckSummary | null;
  checking: boolean;
  /** The last refusal or error from a command (not a job's outcome). */
  error: string | null;
  /** "I've read this" on the last step. */
  ack: boolean;
  backupJob: BackupJob | null;
  flash: FlashJob | null;
  /** Waiting for install_flash to say the first record is going. */
  starting: boolean;
  device: DeviceStatus;
  dir: string;
  /** Backups of the pedal connected with the custom firmware (build 66 on); null: not known. */
  matches: string[] | null;
  /** The data backup made while this page was open (its file): the firmware's own record of it goes when the pedal
   * drops its connection for update mode, so the page keeps it until it is opened again. */
  dataBackup: string | null;
}

let s: InstallState = {
  open: false,
  fromSettings: false,
  introDone: false,
  agreed: false,
  step: 1,
  backups: [],
  choice: null,
  source: null,
  check: null,
  checking: false,
  error: null,
  ack: false,
  backupJob: null,
  flash: null,
  starting: false,
  device: { state: "idle" },
  dir: "",
  matches: null,
  dataBackup: null,
};
const listeners = new Set<() => void>();
const set = (patch: Partial<InstallState>) => {
  s = { ...s, ...patch };
  listeners.forEach((l) => l());
};

export function useInstall<T>(select: (s: InstallState) => T): T {
  return useSyncExternalStore(
    (l) => {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    () => select(s),
  );
}

listen<BackupJob>("install-backup", ({ payload }) => {
  set({ backupJob: payload });
  if (payload.stage === "done" && payload.backup) {
    const id = payload.backup.id;
    void refreshBackups().then(() => chooseBackup(id));
  }
});
listen<DeviceStatus>("install-device", ({ payload }) => set({ device: payload }));
listen<FlashJob>("install-flash", ({ payload }) => set({ flash: payload }));

/** Look at the backups folder again (files put there are taken in; only changed files are read again). */
export async function refreshBackups() {
  try {
    const backups = await invoke<BackupInfo[]>("install_backups");
    set({ backups });
    // the chosen backup is gone or no longer usable: choose again
    const c = s.choice;
    if (c?.type === "backup" && !backups.some((b) => b.id === c.id && b.valid)) set({ choice: null, check: null, source: null, ack: false });
  } catch (e) {
    set({ error: String(e) });
  }
}

export const openBackupsFolder = () => invoke("install_open_folder").catch((e) => set({ error: String(e) }));

/** The chosen backup's id, if a backup is chosen. */
export const backupIdOf = (c: BackupChoice | null) => (c?.type === "backup" ? c.id : null);

/** The choice as the confirm token names it (install.rs `BackupChoice::key`). */
const keyOf = (c: BackupChoice) => (c.type === "backup" ? `backup-${c.id}` : `none-${c.boot.toString(16).padStart(8, "0")}`);

/** The model the custom firmware's `version` reply names ("0.9.0 build 65 model=3": the unit config's BOOT JME=n). */
export function fwPedalModel(version: string | null): string | null {
  const n = version?.match(/model=(\d+)/)?.[1];
  return n === "1" ? "Dual Stomp" : n === "2" ? "Dual Stomp Lite" : n === "3" ? "Tiny Stomp" : null;
}

/** Whether a backup can be this pedal's, by model: its model ("Dual Stomp", or "Dual Stomp / Dual Stomp Lite" when
 *  only the boot program told) must name the connected pedal's. Unknown on either side: it may be. */
export function backupFitsModel(b: BackupInfo, pedal: string | null): boolean {
  const model = b.meta?.model ?? b.bootModel;
  return !pedal || !model || model.split(" / ").includes(pedal);
}

export const modelName = (boot: number) => MODELS.find((m) => m.boot === boot)?.name ?? `0x${boot.toString(16)}`;

export const finishIntro = () => set({ introDone: true });
export const agree = () => set({ agreed: true });

export function openInstall(fromSettings = false) {
  if (s.open) return;
  set({ open: true, fromSettings, introDone: false, agreed: false, dataBackup: null });
  invoke("install_watch", { on: true }).catch(() => {});
  invoke<{ backup: BackupJob | null; flash: FlashJob | null; device: DeviceStatus; dir: string }>("install_state")
    .then((st) => set({ backupJob: st.backup, flash: st.flash, device: st.device, dir: st.dir }))
    .catch(() => {});
  void refreshBackups();
}

export function closeInstall() {
  if (s.flash?.stage === "flashing" || s.starting) return;
  set({ open: false });
  invoke("install_watch", { on: false }).catch(() => {});
}

export const goTo = (step: Step) => set({ step, error: null });

/** A data backup was saved while the page is open (fw state `lastDataBackup`). */
export function noteDataBackup(file: string | null) {
  if (file && s.open && file !== s.dataBackup) set({ dataBackup: file });
}

/** Use this backup: a check made against another one no longer counts. */
export function chooseBackup(id: string | null) {
  if (id === backupIdOf(s.choice) && s.choice) return;
  set({ choice: id == null ? null : { type: "backup", id }, check: null, source: null, ack: false, error: null });
}

/** Go on without a backup, checking files against the model chosen only (Skip the backup…). */
export function skipBackup(boot: number) {
  set({ choice: { type: "none", boot }, check: null, source: null, ack: false, error: null, step: 2 });
}

/** Leave the no-backup mode: back to the Backup step. */
export function makeBackupInstead() {
  set({ choice: null, check: null, source: null, ack: false, error: null, step: 1 });
}

export async function startBackup() {
  set({ error: null });
  invoke("install_dismiss").catch(() => {});
  set({ backupJob: null });
  try {
    await invoke("install_backup_start");
  } catch (e) {
    set({ error: String(e) });
  }
}

export const cancelBackup = () => invoke("install_backup_cancel").catch(() => {});

export async function checkSource(source: Source) {
  const choice = s.choice;
  if (!choice) return;
  set({ source, check: null, checking: true, ack: false, error: null });
  try {
    const check = await invoke<CheckSummary>("install_check", { source, backup: choice });
    // (the choice may have been changed meanwhile)
    if (s.choice && check.token.endsWith(`:${keyOf(s.choice)}`)) set({ check });
  } catch (e) {
    set({ error: String(e) });
  } finally {
    set({ checking: false });
  }
}

/** Flash what was checked. The backend checks everything again and compares the token. */
export async function startFlash() {
  const c = s.check;
  if (!c?.ok || !s.source || !s.choice || !s.ack) return;
  invoke("install_dismiss").catch(() => {});
  set({ flash: null, starting: true, error: null });
  try {
    await invoke("install_flash", { source: s.source, backup: s.choice, token: c.token });
  } catch (e) {
    set({ error: String(e) });
  } finally {
    set({ starting: false });
  }
}

export const setAck = (ack: boolean) => set({ ack });

/** After a finished flash: back to the start, keeping the backup. */
export function startOver() {
  invoke("install_dismiss").catch(() => {});
  set({ step: 2, source: null, check: null, ack: false, flash: null, error: null });
}

/** Which backups belong to the pedal connected with the custom firmware (needs firmware build 66). */
export async function findMatches() {
  try {
    set({ matches: await invoke<string[]>("install_match") });
  } catch {
    set({ matches: null });
  }
}

if (import.meta.hot) import.meta.hot.accept(() => location.reload());
