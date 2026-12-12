// Custom firmware build 77: the effect modules on the pedal, by block (OD/FX, Mod, Delay, Reverb). Install a .osfx
// file (read here first, then sent with `fxput`), delete any (a built-in one: off the pedal's lists, `fxdel`), and install
// a deleted built-in one again (`fxrestore <num>`, or all). The blocks' Type lists come from the same list (fwModules.ts).

import { ArrowCounterClockwiseIcon, TrashIcon, UploadSimpleIcon } from "@phosphor-icons/react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { useState } from "react";
import { fwJob, useFw, type FxFile, type FxModule } from "../fw";
import { BLOCKS } from "../fwParams";
import { dspShare, isInstalledNum, isStereo, kindName, MODULE_KINDS, sizeText } from "../fwModules";
import { ask } from "../dialogs";
import { Message, Modal } from "./Modal";
import "./Models.css";
import "./FwEffects.css";

/** A place in the pedal's module store: 32 KB, its first 64 bytes the record (analysis/modules-install.md); the
 * pedal says (`fxlist max=`). */
const PLACE_MAX = 32768 - 64;

// Every effect is a module: the ones that come with the firmware (built in) are installed like the others; deleting
// one takes it off the pedal's lists (its bytes stay in the firmware, which is where Install gets it back from).
const WHERE = { installed: "Installed", factory: "Installed", hidden: "Not installed", replaced: "Replaced" } as const;

function ModuleRow({ m, busy }: { m: FxModule; busy: boolean }) {
  const factory = m.where === "factory";
  const cpu = dspShare(m.cost);
  const meta = [
    m.ver ? `Version ${m.ver}` : null,
    m.author || null,
    m.where === "installed" ? null : "Comes with the firmware",
    isStereo(m) ? "Stereo" : "Mono",
    sizeText(m.size),
    cpu ? `${cpu} of the DSP` : "Cost not measured",
  ].filter(Boolean);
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
        <span className="fx-name">
          {m.name}
          <span className="fx-where" title={m.where === "replaced" ? "An installed module with the same id plays instead of this built-in one" : undefined}>
            {WHERE[m.where] ?? m.where}
          </span>
        </span>
        <span className="fx-meta">{meta.join(" · ")}</span>
        {m.id && (
          <span className="fx-id" title={`Its number: ${m.num}; what presets store for it: ${m.val}`}>
            {m.id}
          </span>
        )}
      </div>
      {m.where === "hidden" && (
        <span className="slot-actions">
          <button
            className="button button-small button-quiet"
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
            className="button button-small button-quiet"
            disabled={busy || !m.id}
            title={
              !m.id
                ? "This module has no id (an older module format): the pedal can't tell it apart to delete it"
                : "Delete this module from the pedal"
            }
            onClick={remove}
          >
            <TrashIcon size={14} /> Delete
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

/** What a picked file is, what installing it does, then Install or Cancel. */
function InstallDialog({ path, file, onClose }: { path: string; file: FxFile; onClose: () => void }) {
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
          <dt>File</dt>
          <dd className="fx-path" title={path}>
            {path.split(/[\\/]/).pop()}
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

export default function FwEffects() {
  const modules = useFw((s) => s.modules);
  const store = useFw((s) => s.fxStore);
  const busy = useFw((s) => s.busy != null);
  const bluetooth = useFw((s) => s.transport === "bluetooth");
  const [picked, setPicked] = useState<{ path: string; file: FxFile } | null>(null);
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
          <h2 className="fw-title">Effect Modules</h2>
          <p className="fw-sub">
            The effects the OD/FX, Mod, Delay and Reverb blocks can be. Those that come with the firmware are modules like any other: delete
            the ones you don't use, and install them again from here any time, no file needed. Install more from .osfx files, built with the Open Stomp effect SDK.
            {store && (
              <>
                {" "}
                Store: {store.used} of {store.places} places used{store.free != null ? `, ${sizeText(store.free)} free` : ""}.
              </>
            )}
          </p>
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
          <button
            className="button"
            disabled={busy || hidden === 0}
            title={hidden ? `Install the ${hidden} deleted effect${hidden > 1 ? "s" : ""} that come with the firmware again` : "Every effect that comes with the firmware is installed"}
            onClick={() => fwJob({ type: "fxRestore" })}
          >
            <ArrowCounterClockwiseIcon size={15} /> Reinstall Built-in Effects
          </button>
        </div>
      </header>
      {error && <p className="fw-note fw-error-text">{error}</p>}
      <div className="models-grid">
        {kinds.map((k) => (
          <KindList key={k.name} kind={k.kind} name={k.name} modules={k.list} busy={busy} />
        ))}
      </div>
      {picked && <InstallDialog path={picked.path} file={picked.file} onClose={() => setPicked(null)} />}
    </div>
  );
}
