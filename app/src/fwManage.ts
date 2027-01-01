// Everything the user put in the pedal's storage, with what it takes and which presets play it: for Storage › Manage and Models &
// IRs. And what happens when something doesn't fit: Manage opens, says how much is needed, and installs it once there is room.

import { useEffect, useMemo, useSyncExternalStore } from "react";
import { fwJob, lastInstallJob, setFwUi, useFw, type FwJob, type FwSlotAt, type FwState, type NoRoom, type PresetUse, type StoredRef } from "./fw";
import { ask } from "./dialogs";
import { activeShell } from "./fwShells";
import { isInstalledNum, kindBlock, kindName } from "./fwModules";
import { BLOCKS } from "./fwParams";

export interface Thing extends StoredRef {
  key: string;
  name: string;
  /** "NAM Model", "Reverb", "Shell". */
  type: string;
  /** Its block's colour (data-module); none: a shell. */
  module?: string;
  /** What deleting it gives back: whole sectors, a model with its fitted filter. */
  bytes: number;
  /** The presets (0-based) that play it; null: not known. */
  presets: number[] | null;
  /** The shell on the screen. */
  inUse?: boolean;
  filter?: boolean;
}

const SECTOR = 4096;
/** What a file takes: whole sectors, with its record. */
export const taken = (bytes: number) => Math.ceil((bytes + 64) / SECTOR) * SECTOR;
/** The sectors from the one it starts in to its last. */
export const sectors = (at: number, bytes: number) => (bytes ? Math.ceil(((at % SECTOR) + bytes) / SECTOR) * SECTOR : 0);
export const slotTakes = (p: FwSlotAt | null | undefined) => (p ? sectors(p.at, p.bytes) + sectors(p.lightAt, p.lightBytes) : 0);

/** What the saved presets play, read when a page that shows it opens and again when the list of presets changes (USB). */
export function usePresetUses(): PresetUse[] | null {
  const uses = useFw((s) => s.presetUses);
  const presets = useFw((s) => s.presets);
  const usb = useFw((s) => s.connected && s.transport === "usb");
  const list = JSON.stringify(presets);
  useEffect(() => {
    if (usb && list !== "[]") fwJob({ type: "presetUses" });
  }, [usb, list]);
  return usb ? uses : null;
}

const playing = (uses: PresetUse[] | null, what: "nam" | "ir" | "effects", num: number) => uses && uses.filter((u) => u[what].includes(num)).map((u) => u.preset);
export const slotPresets = (uses: PresetUse[] | null, kind: "nam" | "ir", slot: number) => playing(uses, kind, slot);

export const presetNo = (i: number) => `P${String(i + 1).padStart(2, "0")}`;
/** "P01, P04 and 3 more". */
export function presetList(list: number[], most = 4): string {
  return list.length <= most ? list.map(presetNo).join(", ") : `${list.slice(0, most - 1).map(presetNo).join(", ")} and ${list.length - most + 1} more`;
}

/** Everything that can be deleted from the shared storage. */
export function useThings(): Thing[] {
  const uses = usePresetUses();
  const namSlots = useFw((s) => s.namSlots);
  const irSlots = useFw((s) => s.irSlots);
  const namAt = useFw((s) => s.namAt);
  const irAt = useFw((s) => s.irAt);
  const modules = useFw((s) => s.modules);
  const shells = useFw((s) => s.shells);
  return useMemo(() => {
    const slots = (what: "nam" | "ir", names: (string | null)[], at: (FwSlotAt | null)[]): Thing[] =>
      names.flatMap((name, num) =>
        name && at[num]
          ? [{ key: `${what}${num}`, what, num, name, type: what === "nam" ? "NAM Model" : "IR", module: what === "nam" ? "amp" : "cab", bytes: slotTakes(at[num]), presets: playing(uses, what, num), filter: at[num]!.lightBytes > 0 }]
          : [],
      );
    const current = shells && activeShell(shells);
    return [
      ...slots("nam", namSlots, namAt),
      ...slots("ir", irSlots, irAt),
      ...(modules ?? [])
        .filter((m) => m.where === "installed")
        .map((m): Thing => ({
          key: `e${m.num}`,
          what: "effect",
          num: m.num,
          name: m.name,
          type: kindName(m.kind),
          module: BLOCKS.find((b) => b.id === kindBlock(m.kind))?.module,
          bytes: taken(m.size),
          // (one that stands in for a built-in effect has that one's number in the presets, which play the built-in one again)
          presets: isInstalledNum(m.val) ? playing(uses, "effects", m.num) : null,
        })),
      ...(shells?.list ?? []).filter((s) => !s.factory).map((s): Thing => ({ key: `s${s.num}`, what: "shell", num: s.num, name: s.name, type: "Shell", bytes: taken(s.size), presets: null, inUse: s.num === current })),
    ];
  }, [uses, namSlots, irSlots, namAt, irAt, modules, shells]);
}

/** Ask, then delete them. True when it goes ahead. */
export async function deleteThings(list: Pick<Thing, "what" | "num" | "name" | "presets" | "inUse">[]): Promise<boolean> {
  if (!list.length) return false;
  const named = list.length <= 6 ? list.map((x) => x.name).join(", ") : `${list.slice(0, 5).map((x) => x.name).join(", ")} and ${list.length - 5} more`;
  const presets = [...new Set(list.flatMap((x) => x.presets ?? []))].sort((a, b) => a - b);
  const text = [
    list.length > 1 ? `${named}.` : "",
    presets.length ? `${presetList(presets, 8)} ${presets.length === 1 ? "uses" : "use"} ${list.length === 1 ? "it" : "some of them"} and ${presets.length === 1 ? "plays" : "play"} without ${list.length === 1 ? "it" : "them"} afterwards.` : "",
    list.some((x) => x.inUse) ? "The pedal shows Original instead of the shell." : "",
    "You need the files to put them back.".replace(/files to put them/, list.length === 1 ? "file to put it" : "files to put them"),
  ];
  const yes = await ask({ title: list.length === 1 ? `Delete ${list[0].name}?` : `Delete ${list.length} Items?`, text: text.filter(Boolean).join(" "), yes: "Delete", danger: true });
  if (yes) fwJob({ type: "deleteStored", items: list.map(({ what, num }) => ({ what, num })) });
  return yes;
}

// ── something didn't fit ──

export interface Need {
  what: NoRoom["what"];
  name: string;
  bytes: number;
  /** Install it, once there is room. */
  retry: () => void;
  /** What the button says. */
  action?: string;
}
let need: Need | null = null;
const listeners = new Set<() => void>();
export const useNeed = () =>
  useSyncExternalStore(
    (l) => {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    () => need,
  );
export function setNeed(n: Need | null) {
  need = n;
  listeners.forEach((l) => l());
}

/** Storage › Manage's place in the settings is the pages' business (CustomFirmware.tsx sets this). */
let show = () => {};
export const onManage = (f: () => void) => {
  show = f;
};
export function openManage(n: Need | null = null) {
  setNeed(n);
  setFwUi({ stored: false, storage: "manage" });
  show();
}

/** Is there room for it now? */
export function fits(n: Pick<Need, "what" | "bytes">, s: Pick<FwState, "room" | "fxStore" | "shells">): boolean {
  const free = s.room?.free ?? s.fxStore?.free ?? 0;
  if (n.what === "effect") return s.fxStore?.big != null && s.fxStore.big >= n.bytes && s.fxStore.used < s.fxStore.places;
  if (n.what === "shell") return s.shells?.big != null && s.shells.big >= n.bytes && s.shells.list.filter((x) => !x.factory).length < s.shells.most;
  if (n.what === "nam" || n.what === "ir") return (s.room?.[n.what] ?? 0) >= n.bytes;
  return free >= (n.what === "files" ? n.bytes : taken(n.bytes));
}

/** When an install was refused for want of room: open Manage with it. `away`: another page is open that mustn't close by itself. */
export function useNoRoom(away: boolean) {
  const n = useFw((s) => s.message?.noRoom?.n ?? null);
  const what = useFw((s) => s.message?.noRoom?.what ?? null);
  const name = useFw((s) => s.message?.noRoom?.name ?? "");
  const bytes = useFw((s) => s.message?.noRoom?.bytes ?? 0);
  useEffect(() => {
    const job: FwJob | null = lastInstallJob();
    if (n == null || what == null || job == null || away) return;
    openManage({ what, name, bytes, retry: () => fwJob(job), action: job.type === "bulkImport" || job.type === "presetImport" ? "Import" : job.type === "import" ? "Import" : what === "filter" ? "Make It" : "Install" });
    // (only when it happens, not when a page closes later)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [n]);
}
