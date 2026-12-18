// The newest Open Stomp firmware releases on GitHub (fw_release.rs): the newest stable release and, when there is a
// newer one, the newest beta (a pre-release). Looked up once at startup. The stable release is downloaded into the
// Firmware folder when the pedal runs an older one, or when the Install page is open; a beta only when asked. Never
// installed from here: installing stays the Install page's, with the pedal put into update mode by hand.

import { invoke } from "@tauri-apps/api/core";
import { useSyncExternalStore } from "react";

export interface Release {
  /** "1.0.0", or "1.1.0-beta.1" for a beta */
  version: string;
  /** A pre-release. */
  beta: boolean;
  /** From the release's manifest; null for releases without one. */
  build: number | null;
  url: string;
  file: string;
  size: number;
  minManager: string | null;
  /** This Manager can install it. */
  supported: boolean;
  /** The Manager that supports everything in it. */
  recommendedManager: string | null;
  /** This Manager is older than that: some of its features may not work. */
  behind: boolean;
}

/** The newest firmware this Manager was made for (major, minor): a pedal with a newer one gets a warning when the
 *  release it runs can't be looked up. Raise it with each firmware minor release the Manager supports. */
export const KNOWN_FIRMWARE: [number, number] = [1, 2];

interface ReleaseState {
  /** The newest stable release. */
  release: Release | null;
  /** The newest beta, when it is newer than the stable release. */
  beta: Release | null;
  checking: boolean;
  downloading: boolean;
  betaDownloading: boolean;
  /** Where the release's file was saved (this session). */
  downloaded: string | null;
  betaDownloaded: string | null;
  /** The last check or download that failed, said plainly. */
  error: string | null;
  betaError: string | null;
}

let state: ReleaseState = {
  release: null,
  beta: null,
  checking: false,
  downloading: false,
  betaDownloading: false,
  downloaded: null,
  betaDownloaded: null,
  error: null,
  betaError: null,
};
const listeners = new Set<() => void>();
const set = (patch: Partial<ReleaseState>) => {
  state = { ...state, ...patch };
  listeners.forEach((l) => l());
};
const subscribe = (l: () => void) => {
  listeners.add(l);
  return () => listeners.delete(l);
};

export function useRelease<T>(select: (s: ReleaseState) => T): T {
  return useSyncExternalStore(subscribe, () => select(state));
}

/** Look up the newest releases. Offline or no release yet: nothing shown, the error kept for the Install page. */
export async function checkRelease() {
  if (state.checking) return;
  set({ checking: true });
  try {
    const r = await invoke<{ stable: Release | null; beta: Release | null }>("fw_release_check");
    set({ release: r.stable, beta: r.beta, error: null });
  } catch (e) {
    set({ error: String(e) });
  } finally {
    set({ checking: false });
  }
}

/** Download the stable release found into the Firmware folder (kept as it is when it's already there). */
export async function downloadRelease(): Promise<string | null> {
  const r = state.release;
  if (!r?.supported || state.downloading) return null;
  if (state.downloaded) return state.downloaded;
  set({ downloading: true });
  try {
    const path = await invoke<string>("fw_release_download", { beta: false });
    set({ downloaded: path, error: null });
    return path;
  } catch (e) {
    set({ error: String(e) });
    return null;
  } finally {
    set({ downloading: false });
  }
}

/** Download the beta found into the Firmware folder: only when asked. */
export async function downloadBeta(): Promise<string | null> {
  const r = state.beta;
  if (!r?.supported || state.betaDownloading) return null;
  if (state.betaDownloaded) return state.betaDownloaded;
  set({ betaDownloading: true });
  try {
    const path = await invoke<string>("fw_release_download", { beta: true });
    set({ betaDownloaded: path, betaError: null });
    return path;
  } catch (e) {
    set({ betaError: String(e) });
    return null;
  } finally {
    set({ betaDownloading: false });
  }
}

export const openReleasePage = (url: string) => invoke("fw_release_page", { url }).catch(() => {});

/** "1.0.0 build 71" (the pedal's `version` reply, "model=" and all) or "1.1.0-beta.1" as numbers to compare. */
function parse(v: string | null): { ver: number[]; build: number | null } | null {
  const m = v?.match(/^(\d+)\.(\d+)\.(\d+)(?:-[0-9A-Za-z.]+)?(?: build (\d+))?/);
  return m ? { ver: [Number(m[1]), Number(m[2]), Number(m[3])], build: m[4] != null ? Number(m[4]) : null } : null;
}

/** The release is newer than the firmware on the pedal (`version`: its reply). Unknown versions (builds before 63
 *  reported none): newer. Same version: newer only when both builds are known and the release's is higher (a beta's
 *  file holds its version without the suffix: the build tells them apart). */
export function isNewer(r: Release, version: string | null): boolean {
  const rel = parse(r.version);
  if (!rel) return false;
  const ped = parse(version);
  if (!ped) return true;
  for (let i = 0; i < 3; i++) if (rel.ver[i] !== ped.ver[i]) return rel.ver[i] > ped.ver[i];
  return r.build != null && ped.build != null && r.build > ped.build;
}

/** The pedal runs firmware newer than this Manager supports: the release it runs says so (its recommended Manager is
 *  newer than this one), or, when it isn't one of the releases looked up, its version is past KNOWN_FIRMWARE. */
export function firmwareAhead(version: string | null, releases: (Release | null)[]): boolean {
  const ped = parse(version);
  if (!ped) return false;
  for (const r of releases) {
    const rel = r && parse(r.version);
    if (rel && rel.ver.every((x, i) => x === ped.ver[i]) && (r.build == null || r.build === ped.build)) return r.behind;
  }
  const [major, minor] = KNOWN_FIRMWARE;
  return ped.ver[0] > major || (ped.ver[0] === major && ped.ver[1] > minor);
}

/** "1.1.0" or "1.1.0 build 75" */
export const releaseName = (r: Release) => (r.build != null ? `${r.version} build ${r.build}` : r.version);
