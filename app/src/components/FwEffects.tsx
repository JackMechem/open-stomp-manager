// Custom firmware build 77: the effect modules on the pedal, by block (OD/FX, Mod, Delay, Reverb). Install a .osfx
// file (read here first, then sent with `fxput`), delete any (a built-in one: off the pedal's lists, `fxdel`), and install
// a deleted built-in one again (`fxrestore <num>`, or all). The blocks' Type lists come from the same list (fwModules.ts).
// Available: effects from the effects library (fxLibrary.ts) the pedal doesn't have, or has an older version of; Install
// downloads one, checks it and shows it as a picked file is shown.

import { ArrowClockwiseIcon, ArrowCounterClockwiseIcon, ArrowFatLineUpIcon, BooksIcon, CaretRightIcon, FlowArrowIcon, HardDriveIcon, TrashIcon, TrayArrowDownIcon } from "@phosphor-icons/react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { useCallback, useEffect, useMemo, useState } from "react";
import { fwJob, useFw, type FxFile, type FxKnob, type FxModule } from "../fw";
import { BLOCKS, formatValue } from "../fwParams";
import { cableNeeded, dspShare, INSTR_PER_PCT, isInstalledNum, isStereo, kindBlock, knobParam, MODULE_KINDS, noRoom, sizeText } from "../fwModules";
import { fetchLibraryEffect, loadLibrary, type Library, type LibraryEffect } from "../fxLibrary";
import { setLibraryChannel, usePrefs, type LibraryChannel } from "../prefs";
import { openLink } from "../store";
import { openBuilder } from "../builder/store";
import { ask } from "../dialogs";
import { Message, Modal } from "./Modal";
import BackLink from "./BackLink";
import SideContent, { ListSearch, SideItem, useOnPage } from "./SideContent";
import { openManage } from "../fwManage";
import "./Models.css";
import "./FwEffects.css";

/** A place in the pedal's module store: 32 KB, its first 64 bytes the record (analysis/modules-install.md); the
 * pedal says (`fxlist max=`). */
const PLACE_MAX = 32768 - 64;

// Every effect is a module: the ones that come with the firmware (built in) are installed like the others; deleting
// one takes it off the pedal's lists (its bytes stay in the firmware, which is where Install gets it back from).
const SOURCE = { factory: "Built-in", installed: "From a file", hidden: "Not installed", replaced: "Replaced" } as const;

/** A module kind's block: its name, and the colour key its tile in the chain has (data-module). */
function blockOf(kind: number) {
  const b = BLOCKS.find((x) => x.id === kindBlock(kind));
  return { name: b?.name ?? "Other", module: b?.module };
}


/** A file to install: picked, or downloaded from the effects library (`from`: where, shown instead of its name). */
export interface Picked {
  path: string;
  file: FxFile;
  from?: string;
}

/** What a picked file is, what installing it does, then Install or Cancel. */
export function InstallDialog({ path, file, from, onClose }: Picked & { onClose: () => void }) {
  // build 195: models and IRs share the storage too
  const all = useFw((s) => s.room != null);
  const modules = useFw((s) => s.modules) ?? [];
  const store = useFw((s) => s.fxStore);
  const busy = useFw((s) => s.busy != null);
  const same = modules.find((m) => m.where === "installed" && m.id === file.id);
  const factory = modules.find((m) => m.where !== "installed" && m.id === file.id);
  const full = !same && store != null && store.used >= store.places;
  const max = store?.max ?? PLACE_MAX;
  const newer = store?.format != null && file.format > store.format;
  const noSpace = noRoom(store?.big, file.size, "effect", all) ?? (full && store!.big != null ? `the pedal has ${store!.used} installed effects, the most it keeps: delete one first` : null);
  const never =
    file.blocked ??
    (newer ? `it's in module format ${file.format}, newer than this firmware's (${store?.format}): update the firmware` : null) ??
    (file.size > max ? `it's ${sizeText(file.size)}, more than a place in the pedal's store holds (${sizeText(max)})` : null) ??
    (full && store!.big == null
      ? `the pedal's module store is full (${store!.used} of ${store!.places} slots): delete a module installed from a file first. Built-in modules don't use a slot, so deleting one doesn't help`
      : null);
  const blocked = never ?? noSpace;
  const cpu = dspShare(file.cost);
  const knobs = file.knobs.map((k) => k.name).filter(Boolean);
  return (
    <Modal title="Install Effect Module" onClose={onClose} className="fx-install">
      <div className="form">
        <dl className="fx-facts">
          <dt>Name</dt>
          <dd>{file.name || "—"}</dd>
          <dt>Block</dt>
          <dd>{blockOf(file.kind).name}</dd>
          <dt>ID</dt>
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
        ) : from === "Effect Builder" ? (
          <Message tone="dim">Afterwards, choose it as the {blockOf(file.kind).name} block's Type on the pedal or on the Sound page.</Message>
        ) : from ? (
          <Message tone="dim">It's checked against the library's SHA-256. A module can't harm the pedal.</Message>
        ) : (
          <Message tone="dim">Anyone can build and share a module: install only files you trust to sound right. A module can't harm the pedal.</Message>
        )}
        <footer>
          <button type="button" className="button" onClick={onClose}>
            Cancel
          </button>
          {!never && noSpace ? (
            <button
              type="button"
              className="button button-primary"
              onClick={() => {
                onClose();
                openManage({ what: "effect", name: file.name, bytes: file.size, retry: () => fwJob({ type: "fxInstall", path }) });
              }}
            >
              Make Room…
            </button>
          ) : (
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
          )}
        </footer>
      </div>
    </Modal>
  );
}

const CHANNEL_NAME = { stable: "stable", beta: "beta" } as const;

function dateText(iso: string | null) {
  const d = iso ? new Date(iso) : null;
  return d && !Number.isNaN(d.getTime()) ? d.toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" }) : null;
}

/** Where the list came from, in a few quiet words. */
function sourceText(lib: Library) {
  if (lib.source === "bundled") return lib.effects.length ? "Offline copy, from when this Manager was built." : null;
  const when = dateText(lib.date);
  return `(${CHANNEL_NAME[lib.channel]} list)${when ? `, updated ${when}` : ""}.`;
}

/** Why a library effect can't go on this pedal: its module format isn't the firmware's. */
function formatText(e: LibraryEffect, pedalFormat: number | null) {
  return pedalFormat != null && pedalFormat > e.format
    ? `Made for older firmware (module format ${e.format}; this firmware runs ${pedalFormat}): the library hasn't been rebuilt for it yet`
    : `Needs newer firmware${e.minFirmware ? ` (${e.minFirmware} or newer)` : ""}`;
}


/** "12.0%": the DSP share with one decimal (so the column lines up; "about" is in its title), or a dash when not measured. */
const dspCell = (cost: number) => (cost ? `${(cost / INSTR_PER_PCT).toFixed(1)}%` : "—");

/** The block's colour dot and the effect's name, with a quieter line under it when there's more to say. */
function NameCell({ kind, name, sub, onOpen }: { kind: number; name: string; sub?: string | null; onOpen: () => void }) {
  return (
    <td className="fx-cell-name" data-module={blockOf(kind).module}>
      <div className="fx-name-row">
        <span className="fx-dot" aria-hidden />
        <span className="fx-name-text">
          <button className="fx-name" title={`About ${name}`} onClick={onOpen}>
            {name}
          </button>
          {sub && (
            <span className="fx-sub" title={sub}>
              {sub}
            </span>
          )}
        </span>
      </div>
    </td>
  );
}

/** A pedal module's one action: Delete, or Install again when it was deleted (a replaced built-in one has none). */
function PedalAction({ m, busy, wide }: { m: FxModule; busy: boolean; wide?: boolean }) {
  const factory = m.where === "factory";
  const remove = async () => {
    const text = factory
      ? "Presets that use it play that block without it. It comes with the firmware, so you can install it again any time."
      : isInstalledNum(m.val)
        ? `${m.id}, version ${m.ver}. Presets that use it play that block without it until it's installed again.`
        : `${m.id}, version ${m.ver}. The built-in ${m.name} it stands in for plays in its place again.`;
    if (await ask({ title: `Delete ${m.name}?`, text, yes: "Delete", danger: true, key: "module-delete" })) fwJob({ type: "fxDelete", num: m.num });
  };
  if (m.where === "hidden")
    return (
      <button
        className={`button ${wide ? "button-primary" : "button-small"}`}
        disabled={busy}
        title="It comes with the firmware: install it again (no file needed)"
        onClick={() => fwJob({ type: "fxRestore", num: m.num })}
      >
        Install
      </button>
    );
  if (m.where === "replaced") return null;
  const why = !m.id ? "This module has no id (an older module format): the pedal can't tell it apart to delete it" : `Delete ${m.name} from the pedal`;
  return wide ? (
    <button className="button button-danger-quiet flush-end" disabled={busy || !m.id} title={why} onClick={remove}>
      <TrashIcon size={15} /> Delete from Pedal
    </button>
  ) : (
    <button className="icon-button fx-delete" disabled={busy || !m.id} title={why} aria-label={`Delete ${m.name}`} onClick={remove}>
      <TrashIcon size={16} />
    </button>
  );
}

/** A row opens its effect's page: a click anywhere on it but its button, or Enter on its name. */
const rowProps = (onOpen: () => void) => ({
  onClick: (e: React.MouseEvent) => !(e.target as HTMLElement).closest(".fx-act") && onOpen(),
});

function PedalRow({ m, busy, onOpen }: { m: FxModule; busy: boolean; onOpen: () => void }) {
  const fromFile = m.where === "installed";
  return (
    <tr className={`fx-row fx-${m.where}`} {...rowProps(onOpen)}>
      <NameCell kind={m.kind} name={m.name} onOpen={onOpen} sub={fromFile ? `${m.id}, version ${m.ver}${m.author ? `, by ${m.author}` : ""}` : null} />
      <td>{blockOf(m.kind).name}</td>
      <td>{isStereo(m) ? "Stereo" : "Mono"}</td>
      <td className="fx-num">{sizeText(m.size)}</td>
      <td className="fx-num">{dspCell(m.cost)}</td>
      <td
        className={`fx-source ${m.where === "factory" ? "fx-source-plain" : ""}`}
        title={
          m.where === "replaced"
            ? "A module installed from a file with the same id plays instead of this built-in one"
            : fromFile
              ? "Installed from a file: uses one of the module store's slots"
              : "Part of the firmware: uses no slot in the module store"
        }
      >
        {SOURCE[m.where]}
      </td>
      <td className="fx-act">
        <PedalAction m={m} busy={busy} />
      </td>
      <td className="fx-go" aria-hidden>
        <CaretRightIcon size={14} />
      </td>
    </tr>
  );
}

interface LibraryProps {
  e: LibraryEffect;
  busy: boolean;
  /** Why nothing can be installed now (cableNeeded). */
  cable: string | null;
  fetching: boolean;
  pedalFormat: number | null;
  /** Shared storage: the largest effect that fits now. */
  big: number | null;
  onInstall: () => void;
}

/** A library effect's action: Install, or Update to the library's version. */
function LibraryAction({ e, busy, cable, fetching, pedalFormat, big, onInstall, wide }: LibraryProps & { wide?: boolean }) {
  // build 195: models and IRs share the storage too
  const all = useFw((s) => s.room != null);
  const update = e.offer === "update";
  const needs = e.offer === "needsFirmware";
  const room = noRoom(big, e.size, "effect", all);
  const title = needs
    ? formatText(e, pedalFormat)
    : cable
      ? cable
      : room
      ? `It doesn't fit now: ${room}`
      : update
        ? `Download version ${e.version} and install it in place of version ${e.installed}`
        : "Download it: you see what it is before it's sent";
  // already there: said, not offered (it stays in the library's list, so a search still finds it)
  if (e.offer === "installed") return <span className="fx-on-pedal">On the Pedal</span>;
  return (
    <button
      className={`button ${wide ? "" : "button-small"} ${update || wide ? "button-primary" : "button-quiet fx-install"}`}
      disabled={busy || fetching || needs || !!cable}
      title={title}
      onClick={onInstall}
    >
      {update ? <ArrowFatLineUpIcon size={14} /> : <TrayArrowDownIcon size={14} />} {fetching ? "Downloading…" : update ? `Update to ${e.version}` : wide ? "Install on Pedal" : "Install"}
    </button>
  );
}

function LibraryRow(props: LibraryProps & { onOpen: () => void }) {
  const { e, pedalFormat, onOpen } = props;
  const update = e.offer === "update";
  const needs = e.offer === "needsFirmware";
  return (
    <tr className={`fx-row ${needs ? "fx-needs" : ""}`} {...rowProps(onOpen)}>
      <NameCell kind={e.block} name={e.name} onOpen={onOpen} sub={needs ? formatText(e, pedalFormat) : e.description} />
      <td>{blockOf(e.block).name}</td>
      <td>{e.stereo ? "Stereo" : "Mono"}</td>
      <td className="fx-num">{sizeText(e.size)}</td>
      <td className="fx-num">{dspCell(e.cost)}</td>
      <td className="fx-source fx-num" title={e.author ? `By ${e.author}` : undefined}>
        {update ? `${e.version} (pedal: ${e.installed})` : e.version}
      </td>
      <td className="fx-act">
        <LibraryAction {...props} />
      </td>
      <td className="fx-go" aria-hidden>
        <CaretRightIcon size={14} />
      </td>
    </tr>
  );
}

/** A knob's range and default, as the pedal shows its values (a list knob: its choices). */
function knobRange(k: FxKnob) {
  const x = knobParam(k, "k");
  if (x.fmt === "list") return { range: (x.labels ?? []).join(", "), def: x.labels?.[x.def ?? 0] ?? "" };
  return { range: `${formatValue(x, x.lo)} to ${formatValue(x, x.hi)}`, def: x.def != null ? formatValue(x, x.def) : "" };
}

/** One effect's page: what it is (the library's description), its knobs, its figures, and its action. The pedal's
 * copy has the knobs' ranges; the library's entry has the description: whichever there are. */
function EffectPage({ m, e, action, onBack }: { m: FxModule | null; e: LibraryEffect | null; action: React.ReactNode; onBack: () => void }) {
  const kind = m?.kind ?? e!.block;
  const block = blockOf(kind);
  const name = m?.name ?? e!.name;
  const author = m?.author || e?.author;
  const stereo = m ? isStereo(m) : e!.stereo;
  const cost = m?.cost || e?.cost || 0;
  const knobs: { name: string; range?: string; def?: string }[] = m
    ? m.knobs.filter((k) => k.name).map((k) => ({ name: k.name, ...knobRange(k) }))
    : e!.knobs.map((n) => ({ name: n }));
  const builtIn = m?.where === "factory" || m?.where === "hidden" || m?.where === "replaced";
  // where it comes from, and (from the library) whether the pedal has it
  const status = m
    ? m.where === "hidden"
      ? "Built-in; not installed now"
      : m.where === "replaced"
        ? "Built-in; replaced by a module from a file with the same ID"
        : m.where === "factory"
          ? "Built-in"
          : `From a file, version ${m.ver}`
    : "Library";
  const onPedal = m ? null : e!.offer === "update" ? `Version ${e!.installed}; the library has version ${e!.version}` : "No";
  // Escape: back to the list (unless a dialog is open over the page)
  useEffect(() => {
    const key = (ev: KeyboardEvent) => ev.key === "Escape" && !document.querySelector(".modal") && onBack();
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [onBack]);
  return (
    <article className="fx-detail" data-module={block.module}>
      <BackLink label="Back to Modules" onClick={onBack} />
      <header className="fx-detail-head">
        <div>
          <p className="fx-detail-block">
            <span className="fx-dot" aria-hidden /> {block.name}
          </p>
          <h2 className="fx-detail-name">{name}</h2>
          <p className="fx-detail-by">
            {m?.where === "installed" || !m ? `Version ${m?.ver ?? e!.version}` : "Built-in"}
            {author && `, by ${author}`}
          </p>
        </div>
        <div className="fx-detail-action">{action}</div>
      </header>

      <p className={`fx-detail-text ${e?.description || builtIn ? "" : "fx-detail-none"}`}>
        {e?.description || (builtIn
          ? `Comes with the firmware. Choose it in the ${block.name} block's Type list. Deleting it only hides it from the pedal's lists, and Install brings it back without a file.`
          : "Its author didn't write a description.")}
      </p>
      {e?.offer === "needsFirmware" && <Message tone="warn">{formatText(e, null)}.</Message>}

      <div className="fx-detail-grid">
        <section>
          <h3 className="fx-detail-h">Knobs</h3>
          {knobs.length && !m ? (
            // from the library: only their names are known until it's on the pedal
            <p className="fx-knob-names">{knobs.map((k) => k.name).join(", ")}</p>
          ) : knobs.length ? (
            <table className="fx-knobs">
              <thead>
                <tr>
                  <th scope="col">Name</th>
                  <th scope="col">Range</th>
                  <th scope="col" className="fx-num">
                    Default
                  </th>
                </tr>
              </thead>
              <tbody>
                {knobs.map((k) => (
                  <tr key={k.name}>
                    <th scope="row">{k.name}</th>
                    <td>{k.range}</td>
                    <td className="fx-num">{k.def}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          ) : (
            <p className="fx-detail-none">It has no knobs.</p>
          )}
          {!m && knobs.length > 0 && <p className="fx-detail-note">Their ranges show here once it's on the pedal.</p>}
        </section>
        <section>
          <h3 className="fx-detail-h">Details</h3>
          <dl className="fx-facts fx-detail-facts">
            <dt>Source</dt>
            <dd>{status}</dd>
            {onPedal && (
              <>
                <dt>On the pedal</dt>
                <dd>{onPedal}</dd>
              </>
            )}
            <dt>Channels</dt>
            <dd>{stereo ? "Stereo" : "Mono"}</dd>
            <dt>DSP</dt>
            <dd>
              {cost ? `About ${dspCell(cost)}` : "Not measured"}
              {e?.costStereo ? `; ${dspCell(e.costStereo)} as a stereo block` : ""}
            </dd>
            <dt>Size</dt>
            <dd>{sizeText(m?.size ?? e!.size)}</dd>
            {(m?.id || e?.id) && (
              <>
                <dt>ID</dt>
                <dd className="fx-mono">{m?.id || e?.id}</dd>
              </>
            )}
            {e?.minFirmware && (
              <>
                <dt>Firmware</dt>
                <dd>{e.minFirmware} or newer</dd>
              </>
            )}
          </dl>
        </section>
      </div>
    </article>
  );
}

/** The effects library's list, read once per session and update channel (the Rust side keeps it). */
function useLibrary() {
  const modules = useFw((s) => s.modules);
  const updates = usePrefs((p) => p.updateChannel);
  const own = usePrefs((p) => p.libraryChannel);   // (#79: the library's own channel, or the update channel's)
  const channel = own === "follow" ? null : own;
  const [lib, setLib] = useState<Library | null>(null);
  const [checking, setChecking] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const load = (refresh: boolean) => {
    if (refresh) {
      setChecking(true);
      setError(null);
    }
    loadLibrary(refresh, channel)
      .then(setLib)
      .catch((e) => setError(String(e)))
      .finally(() => refresh && setChecking(false));
  };
  // the offers again whenever the pedal's modules change
  useEffect(() => load(false), [modules, channel, updates]);
  return { lib, checking, error, setError, check: () => load(true) };
}

type View = "pedal" | "library";

/** The table's head: the same columns in both views. */
function Head({ source }: { source: string }) {
  return (
    <>
      {/* the names take the spare width; the other columns are the same on both tabs, so they don't move when you switch */}
      <colgroup>
        <col />
        <col style={{ width: 90 }} />
        <col style={{ width: 84 }} />
        <col style={{ width: 76 }} />
        <col style={{ width: 68 }} />
        <col style={{ width: 110 }} />
        <col style={{ width: 140 }} />
        <col style={{ width: 40 }} />
      </colgroup>
      <thead>
        <tr>
          <th scope="col">Effect</th>
          <th scope="col">Block</th>
          <th scope="col">Channels</th>
          <th scope="col" className="fx-num">Size</th>
          <th scope="col" className="fx-num" title="About how much of the pedal's processing one block of it takes">
            DSP
          </th>
          <th scope="col" className={source === "Version" ? "fx-num" : undefined}>
            {source}
          </th>
          <th scope="col" className="fx-act">
            <span className="sr-only">Actions</span>
          </th>
          <th className="fx-go" aria-hidden />
        </tr>
      </thead>
    </>
  );
}

export default function FwEffects() {
  // build 195: models and IRs share the storage too
  const all = useFw((s) => s.room != null);
  const modules = useFw((s) => s.modules);
  const store = useFw((s) => s.fxStore);
  const pedalFormat = useFw((s) => s.fxStore?.format ?? null);
  const busy = useFw((s) => s.busy != null);
  const cable = useFw(cableNeeded);
  const [picked, setPicked] = useState<Picked | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [view, setView] = useState<View>("pedal");
  const [kind, setKind] = useState<number | null>(null);
  const [query, setQuery] = useState("");
  const [fetching, setFetching] = useState<string | null>(null);
  // the effect whose page is open: a pedal module (by its id, else its place) or a library effect (by id)
  const [opened, setOpened] = useState<{ from: View; key: string } | null>(null);
  const library = useLibrary();
  const libraryChannel = usePrefs((p) => p.libraryChannel);
  const updateChannel = usePrefs((p) => p.updateChannel);
  const { lib } = library;
  const back = useCallback(() => setOpened(null), []);
  const onPage = useOnPage();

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
  const installFromLibrary = async (e: LibraryEffect) => {
    setError(null);
    setFetching(e.id);
    try {
      const got = await fetchLibraryEffect(e.id);
      setPicked({ ...got, from: lib?.source === "bundled" ? "The effects library (offline copy)" : `The effects library (${lib?.channel ?? "stable"})` });
    } catch (err) {
      setError(`${e.name}: ${String(err)}.`);
    } finally {
      setFetching(null);
    }
  };

  // what the search matches: the name, the id, the author, the library's description
  const q = query.trim().toLowerCase();
  const hit = (...parts: (string | null | undefined)[]) => !q || parts.some((p) => p?.toLowerCase().includes(q));
  const blockOrder = (k: number) => {
    const i = MODULE_KINDS.findIndex((x) => x.kind === k);
    return i < 0 ? 99 : i;
  };
  const onPedal = useMemo(() => {
    // by block, then the built-in types in the pedal's order (one installed from a file replacing one in its place),
    // then those installed from files by name, then the ones not installed
    const rank = (m: FxModule) => (m.where === "hidden" ? 2 : isInstalledNum(m.val) ? 1 : 0);
    return [...(modules ?? [])].sort(
      (a, b) =>
        blockOrder(a.kind) - blockOrder(b.kind) ||
        rank(a) - rank(b) ||
        (rank(a) === 0 ? a.val - b.val || (a.where === "installed" ? -1 : 1) : a.name.localeCompare(b.name)),
    );
  }, [modules]);
  const offers = useMemo(
    () => [...(lib?.effects ?? [])].sort((a, b) => blockOrder(a.block) - blockOrder(b.block) || a.name.localeCompare(b.name)),
    [lib],
  );

  if (modules == null) {
    return (
      <div className="fw-page">
        <p className="fw-note">This pedal's firmware has no effect modules: they come with Open Stomp build 77. Update the firmware to install effects.</p>
      </div>
    );
  }

  const inView = (k: number) => kind == null || k === kind;
  const pedalRows = onPedal.filter((m) => inView(m.kind) && hit(m.name, m.id, m.author));
  const libraryRows = offers.filter((e) => inView(e.block) && hit(e.name, e.id, e.author, e.description));
  const rows = view === "pedal" ? pedalRows.length : libraryRows.length;
  const count = (k: number | null) =>
    view === "pedal"
      ? onPedal.filter((m) => (k == null || m.kind === k) && m.where !== "hidden" && hit(m.name, m.id, m.author)).length
      : offers.filter((e) => (k == null || e.block === k) && hit(e.name, e.id, e.author, e.description)).length;
  const hidden = modules.filter((m) => m.where === "hidden").length;
  const updates = offers.filter((e) => e.offer === "update").length;
  const moduleKey = (m: FxModule) => m.id || `#${m.i}`;
  const libraryProps = (e: LibraryEffect) => ({
    e,
    busy,
    cable,
    fetching: fetching === e.id,
    pedalFormat,
    big: store?.big ?? null,
    onInstall: () => installFromLibrary(e),
  });

  // the side panel: the search, which list, and whose effects (an effect's page open: back to the list)
  const pickView = (v: View) => (setView(v), back());
  const pickKind = (k: number | null) => (setKind(k), back());
  const side = (
    <SideContent title="Modules">
      <div className="side-list" role="group" aria-label="Which effects">
        <SideItem icon={HardDriveIcon} on={view === "pedal"} count={modules.filter((m) => m.where !== "hidden").length} onClick={() => pickView("pedal")}>
          On the Pedal
        </SideItem>
        <SideItem icon={BooksIcon} on={view === "library"} count={lib ? offers.length : "…"} dot={updates ? `${updates} update${updates > 1 ? "s" : ""}` : undefined} onClick={() => pickView("library")}>
          Library
        </SideItem>
        <SideItem icon={FlowArrowIcon} on={false} onClick={openBuilder}>
          Effect Builder
        </SideItem>
      </div>
      <div className="side-list" role="group" aria-label="Block">
        <h3 className="side-label">Block</h3>
        <SideItem filter on={kind == null} count={count(null)} onClick={() => pickKind(null)}>
          All Blocks
        </SideItem>
        {MODULE_KINDS.map((k) => (
          <SideItem key={k.kind} filter on={kind === k.kind} count={count(k.kind)} module={blockOf(k.kind).module} onClick={() => pickKind(k.kind)}>
            {blockOf(k.kind).name}
          </SideItem>
        ))}
      </div>
    </SideContent>
  );

  // an effect's page, in place of the list: the pedal's module and the library's entry with the same id, so it reads
  // the same from either view (gone from both, say once deleted: the list again)
  if (opened) {
    const m = modules.find((x) => moduleKey(x) === opened.key && (opened.from === "pedal" || x.where !== "replaced")) ?? null;
    const e = lib?.effects.find((x) => x.id === opened.key) ?? null;
    if (m || e) {
      const action = e && e.offer !== "installed" && (opened.from === "library" || !m) ? <LibraryAction {...libraryProps(e)} wide /> : m ? <PedalAction m={m} busy={busy} wide /> : null;
      return (
        <div className="fw-page fx-page">
          {side}
          <EffectPage m={m} e={e} action={action} onBack={back} />
          {error && <p className="fw-note fw-error-text">{error}</p>}
          {picked && <InstallDialog {...picked} onClose={() => setPicked(null)} />}
        </div>
      );
    }
  }

  return (
    <div className="fw-page fx-page">
      {side}
      <header className="fw-head">
        <div>
          <h2 className="fw-title">Modules</h2>
          <p className="fw-sub">The effects the OD/FX, Mod, Delay and Reverb blocks can play. Install more from the library or a file.</p>
        </div>
        <div className="fw-actions">
          {onPage && (
            <button className="button" onClick={openBuilder} title="Draw your own effect">
              <FlowArrowIcon size={15} /> Effect Builder
            </button>
          )}
          <button
            className="button"
            disabled={busy || !!cable}
            title={cable ?? "Pick a .osfx file: you see what it is before it's sent"}
            onClick={pick}
          >
            <TrayArrowDownIcon size={15} /> Install from File…
          </button>
        </div>
      </header>

      {onPage && (
      <>
      <div className="fx-views" role="tablist" aria-label="Which effects">
        {(["pedal", "library"] as View[]).map((v) => (
          <button key={v} role="tab" aria-selected={view === v} onClick={() => setView(v)}>
            {v === "pedal" ? "On the Pedal" : "Library"}
            <span className="fx-views-count">{v === "pedal" ? modules.filter((m) => m.where !== "hidden").length : lib ? offers.length : "…"}</span>
            {v === "library" && updates > 0 && <span className="fx-update-dot" title={`${updates} update${updates > 1 ? "s" : ""}`} />}
          </button>
        ))}
      </div>
      <div className="fx-bar">
        <div className="choice-options fx-kinds" role="radiogroup" aria-label="Block">
          <button role="radio" aria-checked={kind == null} onClick={() => setKind(null)}>
            All
          </button>
          {MODULE_KINDS.map((k) => (
            <button
              key={k.kind}
              role="radio"
              aria-checked={kind === k.kind}
              data-module={blockOf(k.kind).module}
              className={count(k.kind) === 0 ? "fx-kind-none" : undefined}
              onClick={() => setKind(kind === k.kind ? null : k.kind)}
            >
              <span className="fx-dot" aria-hidden />
              {blockOf(k.kind).name}
              <span className="fx-kinds-count">{count(k.kind)}</span>
            </button>
          ))}
        </div>
      </div>
      </>
      )}
      <div className="list-tools">
        <ListSearch value={query} label="Search effects" onChange={setQuery} />
        {store?.free != null && store.big != null && (
          <button className="link" title="What is on the pedal, by size" onClick={() => openManage()}>
            {sizeText(store.free)} free
          </button>
        )}
      </div>

      {(error || library.error) && <p className="fw-note fw-error-text">{error ?? library.error}</p>}
      {/* #80: a full store, said before an install fails (built-in modules use no slot) */}
      {view === "library" && store?.big === 0 && (
        <p className="fw-note">{all ? "The pedal's storage is full: delete a model, IR, effect or shell to install another." : "The pedal's storage for effects and shells is full: delete an installed effect or shell to install another."}</p>
      )}
      {view === "library" && store && store.big == null && store.used >= store.places && (
        <p className="fw-note">
          The module store is full ({store.used} of {store.places} slots): delete a module installed from a file to install
          another. Built-in modules don't use a slot, so deleting one doesn't free any.
        </p>
      )}

      <div className="fx-table-wrap">
        <table className="fx-table">
          <Head source={view === "pedal" ? "Source" : "Version"} />
          <tbody>
            {view === "pedal"
              ? pedalRows.map((m) => <PedalRow key={m.i} m={m} busy={busy} onOpen={() => setOpened({ from: "pedal", key: moduleKey(m) })} />)
              : libraryRows.map((e) => <LibraryRow key={e.id} {...libraryProps(e)} onOpen={() => setOpened({ from: "library", key: e.id })} />)}
          </tbody>
        </table>
        {rows === 0 && (
          <p className="fx-empty">
            {q
              ? `No effect matches “${query.trim()}”.`
              : view === "library"
                ? lib == null
                  ? "Looking up the effects library…"
                  : lib.effects.length
                    ? "Every effect in the library is on the pedal."
                    : lib.error
                      ? `The effects library can't be reached (${lib.error}), and this Manager has no offline copy of it.`
                      : "The library has no effects yet."
                : "None of this block's effects are on the pedal."}
          </p>
        )}
      </div>

      <footer className="fx-foot">
        {view === "pedal" ? (
          <>
            {store?.big != null && (
              <span title={`${all ? "Models, IRs, effects and shells" : "Effects and shells you install"} share this space. Built-in effects don't take any of it`}>
                {store.used} effect{store.used === 1 ? "" : "s"} installed{store.big === 0 ? ", no room for more" : store.free != null ? `, ${sizeText(store.free)} free` : ""}
              </span>
            )}
            {store && store.big == null && (
              <span title="Built-in effects don't take a slot: only modules installed from a file do">
                Modules from files use {store.used} of {store.places} slots{store.used >= store.places ? " (full)" : store.free != null ? `, ${sizeText(store.free)} free` : ""}.
                Built-in ones use none.
              </span>
            )}
            {hidden > 0 && (
              <button className="button button-small" disabled={busy} onClick={() => fwJob({ type: "fxRestore" })}>
                <ArrowCounterClockwiseIcon size={14} /> Install All {hidden} Built-in Effect{hidden > 1 ? "s" : ""}
              </button>
            )}
          </>
        ) : (
          <>
            <span className="fx-lib-source">
              From the{" "}
              <button className="link" onClick={() => openLink(lib?.repo ?? "https://github.com/JackMechem/open-stomp-effects")}>
                Open Stomp effects library
              </button>
              {lib && (lib.source === "bundled" ? `. ${sourceText(lib) ?? ""}` : ` ${sourceText(lib)}`)}
            </span>
            <label className="fx-lib-channel" title="Which list of the library to show. Manager updates and firmware keep the Manager's own channel.">
              Library channel
              <select className="select" value={libraryChannel} onChange={(x) => setLibraryChannel(x.target.value as LibraryChannel)}>
                <option value="follow">Follow the Manager ({updateChannel === "beta" ? "Beta" : "Stable"})</option>
                <option value="stable">Stable</option>
                <option value="beta">Beta</option>
              </select>
            </label>
            <button className="button button-small" disabled={library.checking} onClick={library.check}>
              <ArrowClockwiseIcon size={14} /> {library.checking ? "Checking…" : "Refresh Library"}
            </button>
          </>
        )}
      </footer>
      {picked && <InstallDialog {...picked} onClose={() => setPicked(null)} />}
    </div>
  );
}
