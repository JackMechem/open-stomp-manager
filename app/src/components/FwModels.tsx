// Custom firmware: the pedal's NAM model slots and IR slots (50 each before v38, 100 from v38; as many as
// its `slots` reply lists), grouped by model (v37: slots named
// "Model | Variant"). Import / Replace / Empty a slot, "Try a File" to play one without saving it, and Import Pack
// to fill the free slots from zips, folders or files, named as `oslink.py import` names them (after a preview).

import { ArrowSquareOutIcon, CaretDownIcon, CaretRightIcon, CheckIcon, FileZipIcon, FolderOpenIcon, FunnelSimpleIcon, PencilSimpleIcon, PlayIcon, RadioIcon, SpeakerHifiIcon, StackIcon, StopIcon, TrashIcon, TrayArrowDownIcon } from "@phosphor-icons/react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { useCallback, useEffect, useRef, useState } from "react";
import { fwCancel, fwJob, useFw, useFwField, type FwKind, type PackPreview } from "../fw";
import { buildOf } from "../fwData";
import { sizeText } from "../fwModules";
import { models } from "../fwSlots";
import { openLink } from "../store";
import { DOCS } from "../text";
import { useAnnounce } from "../announce";
import { Message, Modal } from "./Modal";
import Menu from "./Menu";
import Progress from "./Progress";
import { Tone3000Dialog, Tone3000Logo } from "./Tone3000";
import SideContent, { SideItem, SideSearch, useOnPage } from "./SideContent";
import "./Models.css";
import { ask } from "../dialogs";
import { useAnnounceFound } from "../announce";

/** The slot header's longest name (fw_convert.rs SLOT_NAME_MAX). */
const SLOT_NAME_MAX = 47;
const isAscii = (s: string) => /^[\x20-\x7e]*$/.test(s);

const FILTERS = {
  nam: { name: "NAM model (A2)", extensions: ["nam"] },
  ir: { name: "Impulse response (WAV)", extensions: ["wav", "wave"] },
};
const BOTH = { name: "NAM model or IR", extensions: ["nam", "wav", "wave"] };

async function pickOne(kind: FwKind | null): Promise<{ kind: FwKind; path: string } | null> {
  const picked = await open({
    title: kind === "nam" ? "Import NAM Model" : kind === "ir" ? "Import IR" : "Try a File",
    multiple: false,
    directory: false,
    filters: kind ? [FILTERS[kind]] : [BOTH],
  });
  if (typeof picked !== "string") return null;
  return { kind: kind ?? (picked.toLowerCase().endsWith(".nam") ? "nam" : "ir"), path: picked };
}

/** Pick packs (zips, or loose .nam / .wav files) or folders, then preview what importing them would do. */
async function pickPacks(directory: boolean) {
  const picked = await open({
    title: directory ? "Import Pack Folders" : "Import Packs",
    multiple: true,
    directory,
    filters: directory ? undefined : [{ name: "Pack (zip), NAM model or IR", extensions: ["zip", "nam", "wav"] }],
  });
  const paths = picked == null ? [] : Array.isArray(picked) ? picked : [picked];
  if (paths.length) fwJob({ type: "previewPacks", paths });
}

const two = (i: number) => String(i + 1).padStart(2, "0");
/** A model's slots in the number column: "03–04", or "03, 07" when they aren't next to each other. */
const slotRange = (entries: number[]) => {
  const s = [...entries].sort((a, b) => a - b);
  return s[s.length - 1] - s[0] === s.length - 1 ? `${two(s[0])}–${two(s[s.length - 1])}` : s.map(two).join(", ");
};

/** v73: a NAM slot's fitted filter: a mark when it has one, else a button to make it (nothing while unknown). */
function FittedFilter({ i, name, busy }: { i: number; name: string; busy: boolean }) {
  const has = useFw((s) => s.namLight[i] ?? null);
  if (has == null) return null;
  if (has)
    return (
      <span className="fw-fitted" title={`${name} has a fitted filter: the Amp's Fitted Filter engine can play it`}>
        <CheckIcon size={13} weight="bold" /> Fitted filter
      </span>
    );
  return (
    <button className="button button-small button-quiet fw-fitted-make" disabled={busy} aria-label={`Make Fitted Filter for slot ${i + 1}, ${name}`} title={`Make a fitted filter for ${name} on this computer and save it in slot ${i + 1}`} onClick={() => fwJob({ type: "makeLight", slot: i })}>
      <FunnelSimpleIcon size={14} /> Make Fitted Filter
    </button>
  );
}

function SlotRow({ kind, i, name, label, busy, className = "" }: { kind: FwKind; i: number; name: string | null; label: string; busy: boolean; className?: string }) {
  const what = kind === "nam" ? "NAM model" : "IR";
  // (up to 200 rows of the same buttons: a screen reader hears which one it is on)
  const which = `slot ${i + 1}${name ? `, ${name}` : ""}`;
  const [picked, setPicked] = useState<string | null>(null);
  const [renaming, setRenaming] = useState(false);
  const canRename = (buildOf(useFw((s) => s.version)) ?? 0) >= 139;
  return (
    <li className={`slot ${name ? "" : "slot-empty"} ${className}`}>
      <span className="slot-number">{two(i)}</span>
      <span className="slot-name" title={name ?? undefined}>
        {label}
      </span>
      <span className="slot-actions">
        <button
          className="button button-small button-danger-quiet"
          disabled={!name || busy}
          aria-label={`Empty ${what} ${which}`}
          title={name ? `Empty slot ${i + 1}` : "This slot is already empty"}
          onClick={async () => (await ask({ title: `Empty Slot ${i + 1}?`, text: `${name} is deleted from the pedal. Presets that use this ${what} load nothing in its place.`, yes: "Empty Slot", danger: true, key: "slot-empty" })) && fwJob({ type: "delete", kind, slot: i })}
        >
          <TrashIcon size={14} /> Empty
        </button>
        {/* after Empty (shown only when pointed at), so the buttons always shown sit together */}
        {kind === "nam" && name && <FittedFilter i={i} name={name} busy={busy} />}
        <button
          className="button button-small button-quiet"
          disabled={!name || busy || !canRename}
          aria-label={`Rename ${what} ${which}`}
          title={canRename ? `Rename slot ${i + 1}` : "Renaming needs Open Stomp build 139 or later"}
          onClick={() => setRenaming(true)}
        >
          <PencilSimpleIcon size={14} /> Rename
        </button>
        <button
          className={`button button-small ${name ? "button-quiet" : ""}`}
          disabled={busy}
          aria-label={name ? `Replace ${what} in ${which}` : `Import ${what} into ${which}`}
          title={`Import a ${what} into slot ${i + 1}`}
          onClick={async () => {
            const f = await pickOne(kind);
            if (f) setPicked(f.path);
          }}
        >
          <TrayArrowDownIcon size={14} /> {name ? "Replace…" : "Import…"}
        </button>
      </span>
      {picked && <ImportDialog kind={kind} slot={i} path={picked} replaces={name} onClose={() => setPicked(null)} />}
      {renaming && name && <RenameDialog kind={kind} slot={i} name={name} onClose={() => setRenaming(false)} />}
    </li>
  );
}

/** Build 139: a slot renamed in place (`slotname`): the model or IR, and a model's fitted filter, stay. */
function RenameDialog({ kind, slot, name: was, onClose }: { kind: FwKind; slot: number; name: string; onClose: () => void }) {
  const busy = useFw((s) => s.busy != null);
  const connected = useFw((s) => s.connected);
  const [name, setName] = useState(was);
  const ok = connected && !busy && name.trim() !== "" && name.trim() !== was;
  const submit = () => {
    if (!ok) return;
    fwJob({ type: "renameSlot", kind, slot, name: name.trim() });
    onClose();
  };
  return (
    <Modal title={`Rename ${kind === "nam" ? "NAM Model" : "IR"}`} onClose={onClose}>
      <form
        className="form"
        onSubmit={(e) => {
          e.preventDefault();
          submit();
        }}
      >
        <label className="field">
          Name
          <input autoFocus maxLength={SLOT_NAME_MAX} value={name} onFocus={(e) => e.target.select()} onChange={(e) => setName(e.target.value)} />
        </label>
        {!isAscii(name) && <Message tone="bad">Only plain ASCII characters can be stored; others become “?”.</Message>}
        {!connected && <Message tone="dim">The pedal is not connected.</Message>}
        <footer>
          <button type="button" className="button" onClick={onClose}>
            Cancel
          </button>
          <button type="submit" className="button button-primary" disabled={!ok}>
            Rename
          </button>
        </footer>
      </form>
    </Modal>
  );
}

/** A file chosen for a slot: the name it gets (the model's own, else the file's, ready to change), then Import. Also
 * says, before anything is sent, when the file can't be imported. */
function ImportDialog({ kind, slot, path, replaces, onClose }: { kind: FwKind; slot: number; path: string; replaces: string | null; onClose: () => void }) {
  const what = kind === "nam" ? "NAM Model" : "IR";
  const busy = useFw((s) => s.busy != null);
  const connected = useFw((s) => s.connected);
  const [name, setName] = useState<string | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  useEffect(() => {
    invoke<string>("fw_import_name", { kind, path }).then(setName, (e) => {
      setProblem(String(e));
      setName("");
    });
  }, [kind, path]);
  // the name can be typed once the file is read (autoFocus doesn't focus a field that is still grey)
  const field = useRef<HTMLInputElement>(null);
  const ready = name != null && !problem;
  useEffect(() => {
    if (ready) field.current?.focus();
  }, [ready]);
  const ok = connected && !busy && name != null && name.trim() !== "" && !problem;
  const submit = () => {
    if (!ok) return;
    fwJob({ type: "import", kind, slot, path, name: name.trim() });
    onClose();
  };
  return (
    <Modal title={`${replaces ? "Replace" : "Import"} ${what}`} onClose={onClose}>
      <form
        className="form"
        onSubmit={(e) => {
          e.preventDefault();
          submit();
        }}
      >
        <p className="faint">{path.split(/[\\/]/).pop()}</p>
        <label className="field">
          Name
          <input ref={field} maxLength={SLOT_NAME_MAX} value={name ?? ""} disabled={name == null || !!problem} placeholder={name == null ? "Reading the file…" : undefined} onChange={(e) => setName(e.target.value)} />
        </label>
        {problem && <Message tone="bad">{problem}</Message>}
        {name != null && !isAscii(name) && <Message tone="bad">Only plain ASCII characters can be stored; others become “?”.</Message>}
        {replaces && !problem && (
          <Message tone="warn">
            Slot {slot + 1} gets this file instead of {replaces}. Presets that use this slot play the new one.
          </Message>
        )}
        {!connected && <Message tone="dim">The pedal is not connected.</Message>}
        <footer>
          <button type="button" className="button" onClick={onClose}>
            Cancel
          </button>
          <button type="submit" className={`button ${replaces ? "button-danger" : "button-primary"}`} disabled={!ok}>
            {replaces ? "Replace" : "Import"}
          </button>
        </footer>
      </form>
    </Modal>
  );
}

/** Those with `query` in their name, or in a variant's. */
function matching(list: ReturnType<typeof models>, query: string) {
  const q = query.trim().toLowerCase();
  return q ? list.filter((m) => [m.name, ...m.variants.map((v) => v.name)].some((n) => n.toLowerCase().includes(q))) : list;
}

/** `query`: only the models and IRs with it in their name (or a variant's). */
function SlotList({ kind, slots, busy, query }: { kind: FwKind; slots: (string | null)[]; busy: boolean; query: string }) {
  const [open, setOpen] = useState<Set<string>>(new Set());
  const toggle = (k: string) => setOpen((o) => (o.has(k) ? new Set([...o].filter((x) => x !== k)) : new Set([...o, k])));
  const used = slots.filter(Boolean).length;
  const all = models(slots);
  const q = query.trim().toLowerCase();
  const list = matching(all, query);
  const empty = slots.map((s, i) => (s ? -1 : i)).filter((i) => i >= 0);
  // build 195: a slot takes what its file needs, from the storage everything shares
  const room = useFw((s) => s.room);
  return (
    <section className="slots" aria-label={kind === "nam" ? "Amp models" : "Cabinet IRs"}>
      <header className="slots-head">
        <div>
          <h2 className="section-title">{kind === "nam" ? "Amp Models" : "Cabinet IRs"}</h2>
          <p className="slots-sub">{kind === "nam" ? "NAM captures for the Amp block" : "Impulse responses (up to 85 ms) for the Cab block"}</p>
        </div>
        <span className="slots-count">
          {slots.length ? used : "–"} of {slots.length || "–"} slots used · {all.length} {kind === "nam" ? "models" : "IRs"}
          {room && <span title="Models, IRs, effects and shells share the pedal's storage"> · {room[kind] === 0 ? "no room for more" : `${sizeText(room.free)} free`}</span>}
        </span>
      </header>
      <ol className="slot-list fw-slot-list">
        {slots.length === 0 && <li className="slots-none">Reading the slots…</li>}
        {q && slots.length > 0 && list.length === 0 && <li className="slots-none">No {kind === "nam" ? "model" : "IR"} matches “{query.trim()}”</li>}
        {list.map((m) => {
          if (m.variants.length === 1) {
            const v = m.variants[0];
            return <SlotRow key={v.entry} kind={kind} i={v.entry} name={v.name} label={v.name} busy={busy} />;
          }
          const key = `m:${m.name}`;
          const shown = open.has(key);
          return (
            <li key={key} className="fw-model-group">
              <button className="slot fw-model-row" aria-expanded={shown} onClick={() => toggle(key)} title={shown ? "Hide the variants" : "Show the variants"}>
                <span className="slot-number">{slotRange(m.variants.map((v) => v.entry))}</span>
                <span className="slot-name">
                  {shown ? <CaretDownIcon size={12} weight="bold" /> : <CaretRightIcon size={12} weight="bold" />} {m.name}
                </span>
                <span className="fw-model-count">{m.variants.length} variants</span>
              </button>
              {shown && (
                <ol className="slot-list fw-variants">
                  {m.variants.map((v) => (
                    <SlotRow key={v.entry} kind={kind} i={v.entry} name={v.name} label={v.variant} busy={busy} />
                  ))}
                </ol>
              )}
            </li>
          );
        })}
        {empty.length > 0 && !q && (
          <li className="fw-model-group">
            <button className="slot fw-model-row slot-empty" aria-expanded={open.has("empty")} onClick={() => toggle("empty")}>
              <span className="slot-number" />
              <span className="slot-name">
                {open.has("empty") ? <CaretDownIcon size={12} weight="bold" /> : <CaretRightIcon size={12} weight="bold" />} Empty Slots
              </span>
              <span className="fw-model-count">{empty.length}</span>
            </button>
            {open.has("empty") && (
              <ol className="slot-list fw-variants">
                {empty.map((i) => (
                  <SlotRow key={i} kind={kind} i={i} name={null} label="Empty" busy={busy} />
                ))}
              </ol>
            )}
          </li>
        )}
      </ol>
      {/* under the list, so both lists start at the same height */}
      {kind === "nam" && <FittedFilterNote />}
    </section>
  );
}

/**
 * v73: what a fitted filter is, how long one takes, and Make Fitted Filters for every model without one; or why they
 * can't be made here (an older build, Bluetooth).
 */
function FittedFilterNote() {
  const keys = useFw((s) => s.keys);
  const light = useFw((s) => s.namLight);
  const bluetooth = useFw((s) => s.transport === "bluetooth");
  const secs = useFw((s) => s.lightSecs);
  const busy = useFw((s) => s.busy != null);
  const missing = light.filter((l) => l === false).length;
  const time = secs != null ? `about ${secs} s per model here` : "about 10 to 60 s per model, depending on the computer";
  if (!keys.includes("amp_mode")) return null;
  return (
    <div className="fw-fitted-note">
      <p
        className="slots-sub"
        title="A fitted filter is a lighter version of a model, fitted to it on this computer and saved in its slot: the Amp's Fitted Filter engine plays it."
      >
        Fitted filters play a model with about a quarter of the DSP. {bluetooth ? "Making one needs the USB cable." : light.length > 0 ? `Making one takes ${time}.` : ""}
      </p>
      {light.length > 0 && missing > 0 && (
        <button
          className="button button-small"
          disabled={busy}
          title="Make a fitted filter for every saved model that has none, one after another"
          onClick={() => fwJob({ type: "makeLightAll" })}
        >
          <FunnelSimpleIcon size={14} /> Make Fitted Filters ({missing})
        </button>
      )}
    </div>
  );
}

/** Where a planned file comes from: "pack.zip › dir/x.wav", or a file's own name (the full path on hover). */
function source(display: string) {
  const i = display.lastIndexOf(":");
  if (i > 0 && !/^[A-Za-z]:[\\/]/.test(display.slice(i - 1))) {
    const zip = display.slice(0, i).split(/[\\/]/).pop();
    return `${zip} › ${display.slice(i + 1)}`;
  }
  return display.split(/[\\/]/).pop() ?? display;
}

/** What importing the picked packs would do: names, target slots, what's skipped; then Import or Cancel. */
/** A pack's model name in the preview: the pack's own, ready to change; the preview runs again when it's left. */
function PackName({ pv, i, busy }: { pv: PackPreview; i: number; busy: boolean }) {
  const own = pv.packs[i];
  const given = pv.renames[String(i)] ?? "";
  const [text, setText] = useState(given || own);
  useEffect(() => setText(given || own), [given, own]);
  const apply = () => {
    const t = text.trim();
    if (t === (given || own)) return;
    const renames = { ...pv.renames };
    if (t && t !== own) renames[String(i)] = t;
    else delete renames[String(i)];
    fwJob({ type: "previewPacks", paths: pv.paths, renames });
  };
  return (
    <input
      aria-label={`Model name for ${own || "this file"}`}
      maxLength={SLOT_NAME_MAX}
      value={text}
      placeholder={own || "Its own name"}
      disabled={busy}
      onChange={(e) => setText(e.target.value)}
      onBlur={apply}
      onKeyDown={(e) => {
        if (e.key === "Enter") {
          e.preventDefault();
          apply();
        }
      }}
    />
  );
}

function PackPreviewDialog() {
  const pv = useFw((s) => s.packPreview);
  const busy = useFw((s) => s.busy != null);
  if (!pv) return null;
  const close = () => fwJob({ type: "closePreview" });
  const saves = pv.items.filter((i) => i.action === "save").length;
  const skips = pv.items.filter((i) => i.action === "skip").length;
  const dups = pv.items.filter((i) => i.action === "dup").length;
  const full = pv.items.filter((i) => i.action === "full").length;
  return (
    <Modal title="Import Packs" onClose={close} className="fw-pack-preview">
      <div className="form">
        <p className="fw-note">
          {saves} to save{skips ? `, ${skips} already on the pedal` : ""}
          {dups ? `, ${dups} with the same name as another file here` : ""}
          {full ? `, ${full} won't fit` : ""}. Names are “Model | Variant” for a pack with more than one file of a kind. Files are converted as they're sent; one that
          can't be used is reported at the end.
        </p>
        {pv.notes.map((n) => (
          <Message key={n} tone="warn">
            {n}
          </Message>
        ))}
        {pv.packs.length > 0 && (
          <div className="fw-pack-names">
            <span className="fw-pack-names-head">{pv.packs.length === 1 ? "Model name" : "Model names"}</span>
            {pv.packs.map((_, i) => (
              <PackName key={i} pv={pv} i={i} busy={busy} />
            ))}
          </div>
        )}
        <ol className="fw-preview-list">
          {pv.items.map((it, i) => (
            <li key={i} className={`fw-preview-item fw-preview-${it.action}`} title={it.display}>
              <span className="fw-preview-kind">{i + 1}</span>
              <span className="fw-preview-text">
                <span className="fw-preview-name">
                  {it.kind === "nam" ? "NAM" : "IR"} · {it.name || "(its own name)"}
                </span>
                <span className="fw-preview-source">{source(it.display)}</span>
              </span>
              <span className="fw-preview-action">
                {it.action === "save"
                  ? `→ slot ${two(it.slot ?? 0)}`
                  : it.action === "skip"
                    ? `already in slot ${two(it.slot ?? 0)}`
                    : it.action === "dup"
                      ? `same name as row ${it.row}`
                      : "won't fit"}
              </span>
            </li>
          ))}
        </ol>
        <footer>
          <button type="button" className="button" onClick={close}>
            Cancel
          </button>
          <button type="button" className="button button-primary" disabled={busy || saves === 0} onClick={() => fwJob({ type: "bulkImport", paths: pv.paths, renames: pv.renames })}>
            Import {saves}
          </button>
        </footer>
      </div>
    </Modal>
  );
}

export default function FwModels() {
  const nam = useFw((s) => s.namSlots);
  const ir = useFw((s) => s.irSlots);
  const [packMenu, setPackMenu] = useState<{ x: number; y: number } | null>(null);
  const [t3kMenu, setT3kMenu] = useState<{ x: number; y: number } | null>(null);
  const [t3k, setT3k] = useState<FwKind | null>(null);
  const busy = useFw((s) => s.busy != null);
  const usbNam = useFw((s) => s.usbNam);
  const usbIr = useFw((s) => s.usbIr);
  const [query, setQuery] = useState("");
  const [only, setOnly] = useState<FwKind | null>(null);
  const [namCount, irCount] = [nam, ir].map((s) => (s.length ? models(s).length : null));
  // (no side panel to choose them in: everything)
  const onPage = useOnPage();
  const [q, show] = onPage ? ["", null] : [query, only];
  const found = (kind: FwKind, slots: (string | null)[]) => (show && show !== kind ? 0 : matching(models(slots), q).length);
  useAnnounceFound(q, found("nam", nam) + found("ir", ir), "match", "matches");
  return (
    <div className="fw-page">
      <SideContent title="Models & IRs">
        <SideSearch value={query} label="Search models and IRs" onChange={setQuery} />
        <div className="side-list" role="group" aria-label="Which lists">
          <SideItem icon={StackIcon} on={only == null} count={namCount == null || irCount == null ? "…" : namCount + irCount} onClick={() => setOnly(null)}>
            All
          </SideItem>
          <SideItem icon={RadioIcon} on={only === "nam"} count={namCount ?? "…"} onClick={() => setOnly("nam")}>
            Amp Models
          </SideItem>
          <SideItem icon={SpeakerHifiIcon} on={only === "ir"} count={irCount ?? "…"} onClick={() => setOnly("ir")}>
            Cabinet IRs
          </SideItem>
        </div>
      </SideContent>
      <header className="fw-head">
        <div>
          <h2 className="fw-title">Models &amp; IRs</h2>
          <p className="fw-sub">
            Your amp captures and cabinet IRs on the pedal. A pack (a zip or a folder) becomes one model, with its files as variants. Try a File plays a file without saving it.{" "}
            <button className="link" onClick={() => openLink(`${DOCS}nam-and-irs`)}>
              Guide to Models &amp; IRs <ArrowSquareOutIcon size={13} />
            </button>
            {(usbNam || usbIr) && (
              <>
                {" "}
                Tried this session: {[usbNam && `model “${usbNam}”`, usbIr && `IR “${usbIr}”`].filter(Boolean).join(", ")}.
              </>
            )}
          </p>
        </div>
        <div className="fw-actions">
          <button
            className="button"
            disabled={busy}
            aria-haspopup="menu"
            title="Save a pack of models or IRs into free slots: from zip files, or from a folder"
            onClick={(e) => {
              const r = e.currentTarget.getBoundingClientRect();
              setPackMenu({ x: r.left, y: r.bottom + 4 });
            }}
          >
            <TrayArrowDownIcon size={15} /> Import Pack <CaretDownIcon size={12} />
          </button>
          {packMenu && (
            <Menu
              x={packMenu.x}
              y={packMenu.y}
              onClose={() => setPackMenu(null)}
              items={[
                { label: "From Zip Files…", icon: <FileZipIcon size={15} />, hint: "Pick .zip packs (or .nam / .wav files)", onSelect: () => pickPacks(false) },
                {
                  label: "From a Folder…",
                  icon: <FolderOpenIcon size={15} />,
                  hint: "A folder holding files is one pack; a folder holding only folders and zips is a pack each",
                  onSelect: () => pickPacks(true),
                },
              ]}
            />
          )}
          <button
            className="button"
            disabled={busy}
            aria-haspopup="menu"
            aria-label="Browse TONE3000"
            title="Pick amp captures or IRs from the TONE3000 library and import them"
            onClick={(e) => {
              const r = e.currentTarget.getBoundingClientRect();
              setT3kMenu({ x: r.left, y: r.bottom + 4 });
            }}
          >
            Browse <Tone3000Logo /> <CaretDownIcon size={12} />
          </button>
          {t3kMenu && (
            <Menu
              x={t3kMenu.x}
              y={t3kMenu.y}
              onClose={() => setT3kMenu(null)}
              items={[
                { label: "Amp and Pedal Captures (NAM)…", hint: "A2 models, the kind the pedal plays", onSelect: () => setT3k("nam") },
                { label: "Cabinet IRs…", onSelect: () => setT3k("ir") },
              ]}
            />
          )}
          {t3k && <Tone3000Dialog kind={t3k} onClose={() => setT3k(null)} />}
          <button
            className="button button-quiet flush-end"
            disabled={busy}
            title="Load a NAM model or IR into the pedal without saving it (it's gone after a power cycle)"
            onClick={async () => {
              const f = await pickOne(null);
              if (f) fwJob({ type: "import", kind: f.kind, slot: null, path: f.path, name: null });
            }}
          >
            <PlayIcon size={15} /> Try a File…
          </button>
        </div>
      </header>
      <div className="models-grid models-grid-fw">
        {show !== "ir" && <SlotList kind="nam" slots={nam} busy={busy} query={q} />}
        {show !== "nam" && <SlotList kind="ir" slots={ir} busy={busy} query={q} />}
      </div>

      <PackPreviewDialog />
    </div>
  );
}

/** Firmware #94: why the pedal kept a block off, switched one off or stopped an effect: the message on its own screen, from
 * the status line (`note=<how many so far>:<text, spaces as _>`; none yet: no field). One from before connecting isn't
 * shown. It stays until dismissed, or until the next one. */
export function PedalNote() {
  const field = useFwField((f) => (f.t == null ? null : (f.note ?? "0:")));
  const seen = useRef<string | null>(null);
  const [text, setText] = useState<string | null>(null);
  useEffect(() => {
    const was = seen.current;
    seen.current = field;
    if (field == null) setText(null);
    else if (was != null && field !== was) {
      const said = field.slice(field.indexOf(":") + 1).replace(/_/g, " ");
      setText(said ? `Pedal: ${said}` : null);
    }
  }, [field]);
  useAnnounce(text);
  const dismiss = useCallback(() => setText(null), []);
  if (!text) return null;
  return (
    <div className="fw-message" data-pedal-note>
      <span className="fw-message-text">{text}</span>
      <button className="icon-button fw-message-close" aria-label="Dismiss" title="Dismiss" onClick={dismiss}>
        ×
      </button>
    </div>
  );
}

/** What the pedal link is doing (with progress and Stop for a bulk import), or the last outcome. */
export function FwActivity() {
  const busy = useFw((s) => s.busy);
  const progress = useFw((s) => s.progress);
  const cancellable = useFw((s) => s.cancellable);
  const message = useFw((s) => s.message);
  if (!busy && !message) return null;
  return (
    <div className={`fw-message ${message?.error && !busy ? "fw-error" : ""}`}>
      <span className="fw-message-text">{busy ? `${busy}…` : message?.text}</span>
      {busy && progress && (
        <Progress className="move-bar fw-progress" label="Progress" done={progress[0]} total={progress[1]} />
      )}
      {busy && cancellable && (
        <button className="button button-small" onClick={fwCancel}>
          <StopIcon size={13} weight="fill" /> Stop
        </button>
      )}
      {!busy && (
        <button className="icon-button fw-message-close" aria-label="Dismiss" title="Dismiss" onClick={() => fwJob({ type: "clearMessage" })}>
          ×
        </button>
      )}
    </div>
  );
}
