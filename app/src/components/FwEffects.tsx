// Custom firmware build 77: the effect modules on the pedal, by block (OD/FX, Mod, Delay, Reverb). Install a .osfx
// file (read here first, then sent with `fxput`), delete any (a built-in one: off the pedal's lists, `fxdel`), and install
// a deleted built-in one again (`fxrestore <num>`, or all). The blocks' Type lists come from the same list (fwModules.ts).
// Available: effects from the effects library (fxLibrary.ts) the pedal doesn't have, or has an older version of; Install
// downloads one, checks it and shows it as a picked file is shown.

import { ArrowCounterClockwiseIcon, ArrowFatLineUpIcon, TrashIcon, UploadSimpleIcon } from "@phosphor-icons/react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { useEffect, useState } from "react";
import { fwJob, useFw, type FxFile, type FxModule } from "../fw";
import { BLOCKS } from "../fwParams";
import { dspShare, isInstalledNum, isStereo, kindName, MODULE_KINDS, sizeText } from "../fwModules";
import { fetchLibraryEffect, loadLibrary, type Library, type LibraryEffect } from "../fxLibrary";
import { usePrefs } from "../prefs";
import { openLink } from "../store";
import { ask } from "../dialogs";
import { Message, Modal } from "./Modal";
import "./Models.css";
import "./FwEffects.css";

/** A place in the pedal's module store: 32 KB, its first 64 bytes the record (analysis/modules-install.md); the
 * pedal says (`fxlist max=`). */
const PLACE_MAX = 32768 - 64;

// Every effect is a module: the ones that come with the firmware (built in) are installed like the others; deleting
// one takes it off the pedal's lists (its bytes stay in the firmware, which is where Install gets it back from).
// Built-in is what most rows are, so only the exceptions carry a word (and installed ones a "From File" tag).
const WHERE = { installed: null, factory: null, hidden: "Not installed", replaced: "Replaced" } as const;

function ModuleRow({ m, busy }: { m: FxModule; busy: boolean }) {
  const factory = m.where === "factory";
  const cpu = dspShare(m.cost);
  // what matters when choosing what to keep: how heavy it is; where it's from and its version under it, quieter
  const meta = [isStereo(m) ? "Stereo" : "Mono", sizeText(m.size), cpu ? `${cpu} DSP` : "DSP not measured"];
  // an installed module's id, version and author under it; a built-in one's (the same on every row) on hover
  const about = [m.id || null, m.ver ? `version ${m.ver}` : null, m.author || null].filter(Boolean).join(" · ");
  const remove = async () => {
    const q = factory
      ? `Delete ${m.name}? Presets that use it play that block without it. It comes with the firmware, so Install on this page puts it back any time.`
      : isInstalledNum(m.val)
        ? `Delete ${m.name} (${m.id}, version ${m.ver}) from the pedal? Presets that use it play that block without it until it's installed again.`
        : `Delete ${m.name} (${m.id}, version ${m.ver}) from the pedal? The built-in ${m.name} it stands in for plays in its place again.`;
    if (await ask(q, "Delete")) fwJob({ type: "fxDelete", num: m.num });
  };
  const reinstall = () => fwJob({ type: "fxRestore", num: m.num });
  return (
    <li className={`fx-row fx-${m.where}`}>
      <div className="fx-text">
        <span className="fx-name" title={m.where === "installed" ? undefined : about}>
          {m.name}
          {m.where === "installed" && <span className="fx-tag">From File</span>}
          {WHERE[m.where] !== null && (
            <span className="fx-where" title={m.where === "replaced" ? "An installed module with the same id plays instead of this built-in one" : undefined}>
              {WHERE[m.where] ?? m.where}
            </span>
          )}
        </span>
        <span className="fx-meta">{meta.join(" · ")}</span>
        {m.where === "installed" && (
          <span className="fx-id" title={`Its number: ${m.num}; what presets store for it: ${m.val}`}>
            {about}
          </span>
        )}
      </div>
      {m.where === "hidden" && (
        <span className="slot-actions">
          <button
            className="button button-small"
            disabled={busy}
            title="It comes with the firmware: install it again (no file needed)"
            onClick={reinstall}
          >
            <UploadSimpleIcon size={14} /> Install
          </button>
        </span>
      )}
      {(m.where === "factory" || m.where === "installed") && (
        <span className="slot-actions">
          <button
            className="button button-small button-danger-quiet fx-delete"
            disabled={busy || !m.id}
            title={
              !m.id
                ? "This module has no id (an older module format): the pedal can't tell it apart to delete it"
                : `Delete ${m.name} from the pedal`
            }
            aria-label={`Delete ${m.name}`}
            onClick={remove}
          >
            <TrashIcon size={15} />
          </button>
        </span>
      )}
    </li>
  );
}

function KindList({ kind, name, modules, busy }: { kind: number | null; name: string; modules: FxModule[]; busy: boolean }) {
  const block = BLOCKS.find((b) => b.name === name);
  const shown = modules.filter((m) => m.where === "factory" || m.where === "installed").length;
  const notInstalled = modules.filter((m) => m.where === "hidden").length;
  // the factory types in the pedal's order (an installed one replacing one in its place), then installed ones by name,
  // then hidden ones
  const rank = (m: FxModule) => (m.where === "hidden" ? 2 : isInstalledNum(m.val) ? 1 : 0);
  const sorted = [...modules].sort((a, b) => rank(a) - rank(b) || (rank(a) === 0 ? a.val - b.val || (a.where === "installed" ? -1 : 1) : a.name.localeCompare(b.name)));
  return (
    <section className="slots fx-kind" aria-label={name} data-module={block?.module}>
      <header className="slots-head">
        <div>
          <h2 className="section-title fx-kind-title">{name}</h2>
          {kind == null && <p className="slots-sub">Modules of a kind no block takes</p>}
        </div>
        <span className="slots-count">
          {shown} installed{notInstalled ? ` · ${notInstalled} not installed` : ""}
        </span>
      </header>
      <ol className="slot-list">
        {sorted.map((m) => (
          <ModuleRow key={m.i} m={m} busy={busy} />
        ))}
        {sorted.length === 0 && <li className="slots-none">None</li>}
      </ol>
    </section>
  );
}

/** A file to install: picked, or downloaded from the effects library (`from`: where, shown instead of its name). */
interface Picked {
  path: string;
  file: FxFile;
  from?: string;
}

/** What a picked file is, what installing it does, then Install or Cancel. */
function InstallDialog({ path, file, from, onClose }: Picked & { onClose: () => void }) {
  const modules = useFw((s) => s.modules) ?? [];
  const store = useFw((s) => s.fxStore);
  const busy = useFw((s) => s.busy != null);
  const same = modules.find((m) => m.where === "installed" && m.id === file.id);
  const factory = modules.find((m) => m.where !== "installed" && m.id === file.id);
  const full = !same && store != null && store.used >= store.places;
  const max = store?.max ?? PLACE_MAX;
  const newer = store?.format != null && file.format > store.format;
  const blocked =
    file.blocked ??
    (newer ? `it's in module format ${file.format}, newer than this firmware's (${store?.format}): update the firmware` : null) ??
    (file.size > max ? `it's ${sizeText(file.size)}, more than a place in the pedal's store holds (${sizeText(max)})` : null) ??
    (full ? "the pedal's module store is full: delete a module first" : null);
  const cpu = dspShare(file.cost);
  const knobs = file.knobs.map((k) => k.name).filter(Boolean);
  return (
    <Modal title="Install Effect Module" onClose={onClose} className="fx-install">
      <div className="form">
        <dl className="fx-facts">
          <dt>Name</dt>
          <dd>{file.name || "—"}</dd>
          <dt>Block</dt>
          <dd>{kindName(file.kind)}</dd>
          <dt>Id</dt>
          <dd className="fx-mono">{file.id || "—"}</dd>
          {file.author && (
            <>
              <dt>Author</dt>
              <dd>{file.author}</dd>
            </>
          )}
          <dt>Version</dt>
          <dd>{file.format >= 2 ? file.version : "—"}</dd>
          <dt>Sound</dt>
          <dd>{isStereo(file) ? "Stereo" : "Mono"}</dd>
          <dt>Knobs</dt>
          <dd>{knobs.length ? knobs.join(", ") : "None"}</dd>
          <dt>Size</dt>
          <dd>{sizeText(file.size)}</dd>
          <dt>Processor</dt>
          <dd>{cpu ? `${cpu} of the DSP` : "Not measured"}</dd>
          <dt>{from ? "From" : "File"}</dt>
          <dd className="fx-path" title={path}>
            {from ?? path.split(/[\\/]/).pop()}
          </dd>
        </dl>
        {blocked ? (
          <Message tone="bad">This file can't be installed: {blocked}.</Message>
        ) : same && same.ver > file.version ? (
          <Message tone="warn">
            The pedal has version {same.ver} of this module, newer than this file's version {file.version}. Installing replaces it with the older one.
          </Message>
        ) : same ? (
          <Message tone="dim">
            Replaces version {same.ver} on the pedal{same.ver === file.version ? " (the same version)" : ""}. Presets that use it keep their settings.
          </Message>
        ) : factory ? (
          <Message tone="dim">The pedal uses it instead of its factory {factory.name}.</Message>
        ) : from ? (
          <Message tone="dim">It's checked against the library's SHA-256. A module can't harm the pedal.</Message>
        ) : (
          <Message tone="dim">Anyone can build and share a module: install only files you trust to sound right. A module can't harm the pedal.</Message>
        )}
        <footer>
          <button type="button" className="button" onClick={onClose}>
            Cancel
          </button>
          <button
            type="button"
            className="button button-primary"
            disabled={busy || blocked != null}
            onClick={() => {
              fwJob({ type: "fxInstall", path });
              onClose();
            }}
          >
            Install
          </button>
        </footer>
      </div>
    </Modal>
  );
}

const CHANNEL_NAME = { stable: "stable", beta: "beta (its main branch)" } as const;

function dateText(iso: string | null) {
  const d = iso ? new Date(iso) : null;
  return d && !Number.isNaN(d.getTime()) ? d.toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" }) : null;
}

/** Where the list came from, in a few quiet words. */
function sourceText(lib: Library) {
  if (lib.source === "bundled") return lib.effects.length ? "Offline copy, from when this Manager was built." : null;
  const when = dateText(lib.date);
  return `Library: ${CHANNEL_NAME[lib.channel]}${when ? `, ${when}` : ""}.`;
}

/** Why a library effect can't go on this pedal: its module format isn't the firmware's. */
function formatText(e: LibraryEffect, pedalFormat: number | null) {
  return pedalFormat != null && pedalFormat > e.format
    ? `Made for older firmware (module format ${e.format}; this firmware runs ${pedalFormat}): the library hasn't been rebuilt for it yet`
    : `Needs newer firmware${e.minFirmware ? ` (${e.minFirmware} or newer)` : ""}`;
}

function AvailableRow({ e, busy, usb, fetching, pedalFormat, onInstall }: {
  e: LibraryEffect;
  busy: boolean;
  usb: boolean;
  fetching: boolean;
  pedalFormat: number | null;
  onInstall: () => void;
}) {
  const cpu = dspShare(e.cost);
  const update = e.offer === "update";
  const needs = e.offer === "needsFirmware";
  const meta = [
    update ? `Version ${e.installed} on the pedal, ${e.version} here` : `Version ${e.version}`,
    e.author || null,
    e.stereo ? "Stereo" : "Mono",
    sizeText(e.size),
    cpu ? `${cpu} of the DSP` : null,
  ].filter(Boolean);
  const title = needs
    ? formatText(e, pedalFormat)
    : !usb
      ? "Installing a module needs the USB cable"
      : update
        ? `Download version ${e.version} and install it in place of version ${e.installed}`
        : "Download it: you see what it is before it's sent";
  return (
    <li className="fx-row fx-library">
      <div className="fx-text">
        <span className="fx-name">
          {e.name}
          <span className="fx-where">{kindName(e.block)}</span>
        </span>
        {e.description && <span className="fx-desc">{e.description}</span>}
        <span className="fx-meta">{needs ? formatText(e, pedalFormat) : meta.join(" · ")}</span>
      </div>
      <span className="slot-actions">
        <button className="button button-small" disabled={busy || fetching || needs || !usb} title={title} onClick={onInstall}>
          {update ? <ArrowFatLineUpIcon size={14} /> : <UploadSimpleIcon size={14} />} {fetching ? "Downloading…" : update ? "Update" : "Install"}
        </button>
      </span>
    </li>
  );
}

/** Effects from the effects library the pedal doesn't have (or has an older version of). */
function Available({ busy, usb, onPicked }: { busy: boolean; usb: boolean; onPicked: (p: Picked) => void }) {
  const modules = useFw((s) => s.modules);
  const pedalFormat = useFw((s) => s.fxStore?.format ?? null);
  const channel = usePrefs((p) => p.updateChannel);
  const [lib, setLib] = useState<Library | null>(null);
  const [checking, setChecking] = useState(false);
  const [fetching, setFetching] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = (refresh: boolean) => {
    if (refresh) {
      setChecking(true);
      setError(null);
    }
    loadLibrary(refresh)
      .then(setLib)
      .catch((e) => setError(String(e)))
      .finally(() => refresh && setChecking(false));
  };
  // read once per session and channel (the Rust side keeps it); the offers again whenever the pedal's modules change
  useEffect(() => load(false), [modules, channel]);

  const install = async (e: LibraryEffect) => {
    setError(null);
    setFetching(e.id);
    try {
      const got = await fetchLibraryEffect(e.id);
      onPicked({ ...got, from: lib?.source === "bundled" ? "The effects library (offline copy)" : `The effects library (${lib?.channel ?? "stable"})` });
    } catch (err) {
      setError(`${e.name}: ${String(err)}.`);
    } finally {
      setFetching(null);
    }
  };

  const list = (lib?.effects ?? []).filter((e) => e.offer !== "installed");
  const onPedal = (lib?.effects.length ?? 0) - list.length;
  return (
    <section className="slots fx-available" aria-label="Available">
      <header className="slots-head">
        <div>
          <h2 className="section-title">Available</h2>
          <p className="slots-sub">
            Effects from the{" "}
            <button className="link" onClick={() => openLink(lib?.repo ?? "https://github.com/JackMechem/open-stomp-effects")}>
              Open Stomp effects library
            </button>{" "}
            that aren't on the pedal.{" "}
            {lib && sourceText(lib) && (
              <span className="fx-source" title={lib.error ? `The library couldn't be reached: ${lib.error}` : undefined}>
                {sourceText(lib)}
              </span>
            )}
          </p>
        </div>
        <span className="slots-count">
          {lib ? `${list.length} available${onPedal ? ` · ${onPedal} installed` : ""}` : null}
          <button className="link fx-check" disabled={checking} onClick={() => load(true)}>
            {checking ? "Checking…" : "Check Again"}
          </button>
        </span>
      </header>
      {error && <p className="fw-note fw-error-text">{error}</p>}
      <ol className="slot-list">
        {list.map((e) => (
          <AvailableRow key={e.id} e={e} busy={busy} usb={usb} fetching={fetching === e.id} pedalFormat={pedalFormat} onInstall={() => install(e)} />
        ))}
        {lib == null && <li className="slots-none">Looking up the effects library…</li>}
        {lib != null && list.length === 0 && (
          <li className="slots-none">
            {lib.effects.length
              ? "Every effect in the library is on the pedal."
              : lib.error
                ? `The effects library can't be reached (${lib.error}), and this Manager has no offline copy of it.`
                : "The library has no effects yet."}
          </li>
        )}
      </ol>
    </section>
  );
}

export default function FwEffects() {
  const modules = useFw((s) => s.modules);
  const store = useFw((s) => s.fxStore);
  const busy = useFw((s) => s.busy != null);
  const bluetooth = useFw((s) => s.transport === "bluetooth");
  const [picked, setPicked] = useState<Picked | null>(null);
  const [error, setError] = useState<string | null>(null);

  const pick = async () => {
    setError(null);
    const path = await open({ title: "Install Effect Module", multiple: false, directory: false, filters: [{ name: "Open Stomp effect module", extensions: ["osfx"] }] });
    if (typeof path !== "string") return;
    try {
      setPicked({ path, file: await invoke<FxFile>("fw_fx_inspect", { path }) });
    } catch (e) {
      setError(`${path.split(/[\\/]/).pop()}: ${String(e)}.`);
    }
  };

  if (modules == null) {
    return (
      <div className="fw-page">
        <p className="fw-note">This pedal's firmware has no effect modules: they come with Open Stomp build 77. Update the firmware to install effects.</p>
      </div>
    );
  }
  const hidden = modules.filter((m) => m.where === "hidden").length;
  const kinds = MODULE_KINDS.map((k) => ({ kind: k.kind as number | null, name: kindName(k.kind), list: modules.filter((m) => m.kind === k.kind) }));
  const other = modules.filter((m) => !MODULE_KINDS.some((k) => k.kind === m.kind));
  if (other.length) kinds.push({ kind: null, name: "Other", list: other });
  return (
    <div className="fw-page">
      <header className="fw-head">
        <div>
          <h2 className="fw-title">Modules</h2>
          <p className="fw-sub">
            Effects for the OD/FX, Mod, Delay and Reverb blocks. Delete the ones you don't use; built-in effects can be installed again
            any time.
          </p>
          {store && (
            <p className="fx-store" title="Built-in effects don't take a place: only modules installed from a file do">
              Modules installed from files: {store.used} of {store.places} slots used{store.free != null ? ` · ${sizeText(store.free)} free` : ""}
            </p>
          )}
        </div>
        <div className="fw-actions">
          <button
            className="button"
            disabled={busy || bluetooth}
            title={bluetooth ? "Installing a module needs the USB cable" : "Pick a .osfx file: you see what it is before it's sent"}
            onClick={pick}
          >
            <UploadSimpleIcon size={15} /> Install Module…
          </button>
          {hidden > 0 ? (
            <button
              className="button"
              disabled={busy}
              title={`Install the ${hidden} deleted effect${hidden > 1 ? "s" : ""} that come with the firmware again`}
              onClick={() => fwJob({ type: "fxRestore" })}
            >
              <ArrowCounterClockwiseIcon size={15} /> Reinstall Built-in Effects
            </button>
          ) : (
            <span className="fx-all-in">All built-in effects installed</span>
          )}
        </div>
      </header>
      {error && <p className="fw-note fw-error-text">{error}</p>}
      <div className="models-grid">
        {kinds.map((k) => (
          <KindList key={k.name} kind={k.kind} name={k.name} modules={k.list} busy={busy} />
        ))}
      </div>
      <Available busy={busy} usb={!bluetooth} onPicked={setPicked} />
      {picked && <InstallDialog {...picked} onClose={() => setPicked(null)} />}
    </div>
  );
}
