// The effects library (github.com/JackMechem/open-stomp-effects, Rust side fx_library.rs): effects that don't come with
// the firmware, listed on the Modules page under Available. The update channel picks its index (Stable: the library's
// newest release, Beta: its main branch), unless the page's Library channel picks one (#79); offline, the copy bundled
// with the Manager.

import { invoke } from "@tauri-apps/api/core";
import type { FxFile } from "./fw";
import type { UpdateChannel } from "./prefs";

/** Install: not on the pedal; Update: an older version is; Installed: this one or newer is; NeedsFirmware: the pedal's
 * firmware runs another module format. */
export type LibraryOffer = "install" | "update" | "installed" | "needsFirmware";

export interface LibraryEffect {
  id: string;
  name: string;
  /** "drive", "mod", "delay", "reverb". */
  kind: string;
  version: number;
  author: string;
  description: string;
  knobs: string[];
  stereo: boolean;
  size: number;
  /** Instructions per 32-sample block (as a mono block); costStereo as a stereo block. */
  cost: number;
  costStereo: number | null;
  sha256: string;
  format: number;
  abi: number;
  minFirmware: string | null;
  file: string;
  url: string | null;
  /** As the pedal numbers its blocks (1 OD/FX, 5 Mod, 6 Delay, 7 Reverb). */
  block: number;
  offer: LibraryOffer;
  /** The version on the pedal. */
  installed: number | null;
}

export interface Library {
  /** online: the channel's published index; bundled: the copy made when this Manager was built. */
  source: "online" | "bundled";
  channel: UpdateChannel;
  /** When the index was made. */
  date: string | null;
  /** Why the published index couldn't be read. */
  error: string | null;
  effects: LibraryEffect[];
  repo: string;
}

/** The library, read over the network once per session and channel (`refresh`: again), with each effect's offer
 * against the pedal's modules now. channel: the list to read (#79); null: the update channel's. */
export const loadLibrary = (refresh: boolean, channel: UpdateChannel | null = null) => invoke<Library>("fx_library", { refresh, channel });

/** Download a library effect and check it (SHA-256, id, version): the saved file, to install as a picked one. */
export const fetchLibraryEffect = (id: string) => invoke<{ path: string; file: FxFile }>("fx_library_fetch", { id });
