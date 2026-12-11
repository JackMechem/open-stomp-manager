// The newest Open Stomp firmware release on GitHub (fw_release.rs): looked up once at startup; downloaded into the
// Firmware folder when the pedal runs an older one, or when the Install page is open. Never installed from here:
// installing stays the Install page's, with the pedal put into update mode by hand.

import { invoke } from "@tauri-apps/api/core";
import { useSyncExternalStore } from "react";

export interface Release {
  /** "1.0.0" */
  version: string;
  /** From the release's manifest; null for releases without one. */
  build: number | null;
  url: string;
  file: string;
  size: number;
  minManager: string | null;
  /** This Manager can install it. */
  supported: boolean;
}

interface ReleaseState {
  release: Release | null;
  checking: boolean;
  downloading: boolean;
  /** Where the release's file was saved (this session). */
  downloaded: string | null;
  /** The last check or download that failed, said plainly. */
  error: string | null;
}

let state: ReleaseState = { release: null, checking: false, downloading: false, downloaded: null, error: null };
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

/** Look up the newest release. Offline or no release yet: nothing shown, the error kept for the Install page. */
export async function checkRelease() {
  if (state.checking) return;
  set({ checking: true });
  try {
    set({ release: await invoke<Release>("fw_release_check"), error: null });
  } catch (e) {
    set({ error: String(e) });
  } finally {
    set({ checking: false });
  }
}

/** Download the release found into the Firmware folder (kept as it is when it's already there). */
export async function downloadRelease(): Promise<string | null> {
  const r = state.release;
  if (!r?.supported || state.downloading) return null;
  if (state.downloaded) return state.downloaded;
  set({ downloading: true });
  try {
    const path = await invoke<string>("fw_release_download");
    set({ downloaded: path, error: null });
    return path;
  } catch (e) {
    set({ error: String(e) });
    return null;
  } finally {
    set({ downloading: false });
  }
}

export const openReleasePage = (url: string) => invoke("fw_release_page", { url }).catch(() => {});

/** "1.0.0 build 71" (the pedal's `version` reply, "model=" and all) as numbers to compare. */
function parse(v: string | null): { ver: number[]; build: number | null } | null {
  const m = v?.match(/^(\d+)\.(\d+)\.(\d+)(?: build (\d+))?/);
  return m ? { ver: [Number(m[1]), Number(m[2]), Number(m[3])], build: m[4] != null ? Number(m[4]) : null } : null;
}

/** The release is newer than the firmware on the pedal (`version`: its reply). Unknown versions (builds before 63
 *  reported none): newer. Same version: newer only when both builds are known and the release's is higher. */
export function isNewer(r: Release, version: string | null): boolean {
  const rel = parse(r.version);
  if (!rel) return false;
  const ped = parse(version);
  if (!ped) return true;
  for (let i = 0; i < 3; i++) if (rel.ver[i] !== ped.ver[i]) return rel.ver[i] > ped.ver[i];
  return r.build != null && ped.build != null && r.build > ped.build;
}

/** "1.1.0" or "1.1.0 build 75" */
export const releaseName = (r: Release) => (r.build != null ? `${r.version} build ${r.build}` : r.version);
