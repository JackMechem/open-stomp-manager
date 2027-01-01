// Custom firmware: the pedal's NAM models and IRs (as many as there is room for from build 199, 100 of each before), by amp and cab:
// slots named "Model | Variant" (v37) are one amp's variants. An amp is renamed once for all of them, several are deleted or put
// under one amp together, and a file goes into a free slot by itself. "Try a File" plays one without saving it; Import Pack
// takes zips, folders or files, named as `oslink.py import` names them (after a preview).

import { ArrowSquareOutIcon, CaretDownIcon, CaretRightIcon, CheckSquareIcon, DotsThreeIcon, FileZipIcon, FolderOpenIcon, FoldersIcon, FunnelSimpleIcon, PencilSimpleIcon, PlayIcon, RadioIcon, SpeakerHifiIcon, StackIcon, StopIcon, SwapIcon, TrashIcon, TrayArrowDownIcon } from "@phosphor-icons/react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { useCallback, useEffect, useId, useRef, useState } from "react";
import { fwCancel, fwJob, useFw, useFwField, type FwKind, type PackPreview } from "../fw";
import { buildOf } from "../fwData";
import { deleteThings, openManage, presetList, slotPresets, slotTakes, usePresetUses } from "../fwManage";
import { size } from "../fwStorage";
import { freeSlot, isGrouped, modelPart, models, noLimit, SEP, usedText, variantPart, type Model } from "../fwSlots";
import { openLink } from "../store";
import { DOCS } from "../text";
import { useAnnounce } from "../announce";
import { Message, Modal } from "./Modal";
import Menu, { type MenuItem } from "./Menu";
import Progress from "./Progress";
import { Tone3000Dialog, Tone3000Logo } from "./Tone3000";
import SideContent, { ListSearch, SideItem, useOnPage } from "./SideContent";
import "./Models.css";
import "./FwModels.css";
import "./FwManage.css";
import { useAnnounceFound } from "../announce";

/** The slot header's longest name (fw_convert.rs SLOT_NAME_MAX). */
const SLOT_NAME_MAX = 47;
const isAscii = (s: string) => /^[\x20-\x7e]*$/.test(s);

const FILTERS = {
  nam: { name: "NAM model (A2)", extensions: ["nam"] },
  ir: { name: "Impulse response (WAV)", extensions: ["wav", "wave"] },
};
const BOTH = { name: "NAM model or IR", extensions: ["nam", "wav", "wave"] };

/** One file to try. */
async function pickOne(): Promise<{ kind: FwKind; path: string } | null> {
  const picked = await open({ title: "Try a File", multiple: false, directory: false, filters: [BOTH] });
  if (typeof picked !== "string") return null;
  return { kind: picked.toLowerCase().endsWith(".nam") ? "nam" : "ir", path: picked };
}

/** The files to import into a kind's slots (one only, to replace a slot). */
async function pickFiles(kind: FwKind, several: boolean): Promise<string[]> {
  const picked = await open({ title: kind === "nam" ? "Import NAM Models" : "Import IRs", multiple: several, directory: false, filters: [FILTERS[kind]] });
  return picked == null ? [] : Array.isArray(picked) ? picked : [picked];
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

/** What a kind's first name part is called. */
const OWNER = { nam: "Amp", ir: "Cab" } as const;
const WHAT = { nam: "model", ir: "IR" } as const;
const join = (owner: string, variant: string) => [owner.trim(), variant.trim()].filter(Boolean).join(SEP);
/** "Amp | Variant", or a plain name. */
const split = (name: string) => (isGrouped(name) ? { owner: modelPart(name), variant: variantPart(name) } : { owner: name, variant: "" });
const tooLong = (names: string[]) => names.filter((n) => n.length > SLOT_NAME_MAX).length;

/** An amp's (or cab's) name and its variants' names, all at once; several loose ones get one here. Without a name of its own
 * each is named by itself. Build 139 (`slotname`): the models, IRs and fitted filters stay. */
function NamesDialog({ kind, items, group, onClose }: { kind: FwKind; items: { slot: number; name: string }[]; group: boolean; onClose: () => void }) {
  const busy = useFw((s) => s.busy != null);
  const connected = useFw((s) => s.connected);
  const one = items.length === 1;
  const was = items.map((x) => split(x.name));
  const [owner, setOwner] = useState(group && !was.every((w) => w.owner === was[0].owner) ? "" : was[0].owner);
  // (put together: a plain name becomes its variant's)
  const [variants, setVariants] = useState(was.map((w) => (group ? w.variant || w.owner : w.variant)));
  const names = items.map((_, i) => join(owner, variants[i]));
  const changed = items.flatMap((x, i) => (names[i] !== x.name ? [{ slot: x.slot, name: names[i] }] : []));
  const long = tooLong(names);
  const missing = names.some((n) => !n) || (group && !owner.trim());
  const ok = connected && !busy && !long && !missing && changed.length > 0;
  const submit = () => {
    if (!ok) return;
    fwJob({ type: "renameSlots", kind, items: changed });
    onClose();
  };
  return (
    <Modal title={group ? `Group as One ${OWNER[kind]}` : one ? `Rename ${kind === "nam" ? "Model" : "IR"}` : `Rename ${OWNER[kind]}`} onClose={onClose}>
      <form
        className="form"
        onSubmit={(e) => {
          e.preventDefault();
          submit();
        }}
      >
        <label className="field">
          {OWNER[kind]}
          <input autoFocus value={owner} maxLength={SLOT_NAME_MAX} onFocus={(e) => e.target.select()} onChange={(e) => setOwner(e.target.value)} />
        </label>
        <div className="field fw-names">
          {one ? "Variant (optional)" : "Variants"}
          {variants.map((v, i) => (
            <input
              key={items[i].slot}
              value={v}
              aria-label={one ? "Variant" : `Variant ${i + 1}, was ${variantPart(items[i].name)}`}
              aria-invalid={names[i].length > SLOT_NAME_MAX || undefined}
              maxLength={SLOT_NAME_MAX}
              placeholder={one ? "A setting, a microphone…" : undefined}
              onChange={(e) => setVariants(variants.map((x, k) => (k === i ? e.target.value : x)))}
            />
          ))}
        </div>
        {long > 0 && (
          <Message tone="bad">
            {one ? "The name is" : `${long} of the names ${long === 1 ? "is" : "are"}`} too long: {OWNER[kind].toLowerCase()} and variant together can have {SLOT_NAME_MAX - SEP.length} characters.
          </Message>
        )}
        {!names.every(isAscii) && <Message tone="bad">Only plain ASCII characters can be stored; others become “?”.</Message>}
        {!connected && <Message tone="dim">The pedal is not connected.</Message>}
        <footer>
          <button type="button" className="button" onClick={onClose}>
            Cancel
          </button>
          <button type="submit" className="button button-primary" disabled={!ok}>
            {group ? "Group" : "Rename"}
          </button>
        </footer>
      </form>
    </Modal>
  );
}

/** A file chosen to import: its amp and variant (the model's own name, else the file's, ready to change) and the slot it goes to, the
 * first free one unless another is chosen. `slot`: it replaces what is there. Also says, before anything is sent, when the file
 * can't be imported. */
function ImportDialog({ kind, slot: into, path, onClose }: { kind: FwKind; slot: number | null; path: string; onClose: () => void }) {
  const busy = useFw((s) => s.busy != null);
  const connected = useFw((s) => s.connected);
  const slots = useFw((s) => (kind === "nam" ? s.namSlots : s.irSlots));
  // (older firmware has 100 numbered places to choose from)
  const free = noLimit(slots) ? [] : slots.flatMap((n, i) => (n ? [] : [i]));
  const [slot, setSlot] = useState<number | null>(into ?? freeSlot(slots));
  const replaces = into == null ? null : slots[into];
  const [owner, setOwner] = useState<string | null>(null);
  const [variant, setVariant] = useState("");
  const [problem, setProblem] = useState<string | null>(null);
  const list = useId();
  useEffect(() => {
    invoke<string>("fw_import_name", { kind, path }).then(
      (name) => {
        const s = split(name);
        setOwner(s.owner);
        setVariant(s.variant);
      },
      (e) => {
        setProblem(String(e));
        setOwner("");
      },
    );
  }, [kind, path]);
  // the name can be typed once the file is read (autoFocus doesn't focus a field that is still grey)
  const field = useRef<HTMLInputElement>(null);
  const ready = owner != null && !problem;
  useEffect(() => {
    if (ready) field.current?.focus();
  }, [ready]);
  const name = join(owner ?? "", variant);
  const ok = connected && !busy && ready && !!owner?.trim() && name.length <= SLOT_NAME_MAX && slot != null;
  const submit = () => {
    if (!ok) return;
    fwJob({ type: "import", kind, slot, path, name });
    onClose();
  };
  return (
    <Modal title={`${replaces ? "Replace" : "Import"} ${kind === "nam" ? "NAM Model" : "IR"}`} onClose={onClose}>
      <form
        className="form"
        onSubmit={(e) => {
          e.preventDefault();
          submit();
        }}
      >
        <p className="faint">{path.split(/[\\/]/).pop()}</p>
        <label className="field">
          {OWNER[kind]}
          <input ref={field} list={list} maxLength={SLOT_NAME_MAX} value={owner ?? ""} disabled={!ready} placeholder={owner == null ? "Reading the file…" : undefined} onChange={(e) => setOwner(e.target.value)} />
          <datalist id={list}>
            {models(slots).map((m, i) => (
              <option key={i} value={m.name} />
            ))}
          </datalist>
        </label>
        <label className="field">
          Variant (optional)
          <input maxLength={SLOT_NAME_MAX} value={variant} disabled={!ready} placeholder={kind === "nam" ? "Clean, Gain 7, DI…" : "SM57, R121, Room…"} onChange={(e) => setVariant(e.target.value)} />
        </label>
        {into == null && free.length > 0 && (
          <label className="field fw-import-slot">
            Slot
            <select value={slot ?? ""} disabled={!ready} onChange={(e) => setSlot(Number(e.target.value))}>
              {free.map((i) => (
                <option key={i} value={i}>
                  {i + 1}
                </option>
              ))}
            </select>
          </label>
        )}
        {problem && <Message tone="bad">{problem}</Message>}
        {slot == null && <Message tone="bad">All {slots.length} slots are used. Delete {kind === "nam" ? "a model" : "an IR"} first.</Message>}
        {name.length > SLOT_NAME_MAX && <Message tone="bad">The name is too long: together they can have {SLOT_NAME_MAX - SEP.length} characters.</Message>}
        {!isAscii(name) && <Message tone="bad">Only plain ASCII characters can be stored; others become “?”.</Message>}
        {replaces && !problem && (
          <Message tone="warn">
            This file replaces {replaces}. Presets that use it play the new one.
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

type Opened = { type: "names"; items: { slot: number; name: string }[]; group: boolean } | { type: "import"; slot: number | null; path: string };

/** A kind's amps (or cabs), each with its variants under it. `query`: only those with it in their name (or a variant's). */
function SlotList({ kind, slots, busy, query }: { kind: FwKind; slots: (string | null)[]; busy: boolean; query: string }) {
  const [open, setOpen] = useState<Set<string>>(new Set());
  const toggle = (k: string) => setOpen((o) => (o.has(k) ? new Set([...o].filter((x) => x !== k)) : new Set([...o, k])));
  const [dialog, setDialog] = useState<Opened | null>(null);
  const [menu, setMenu] = useState<{ x: number; y: number; items: MenuItem[] } | null>(null);
  // the slots ticked; null: not choosing
  const [ticked, setTicked] = useState<Set<number> | null>(null);
  const q = query.trim();
  const all = models(slots);
  const list = matching(all, query);
  const used = slots.filter(Boolean).length;
  const uses = usePresetUses();
  const at = useFw((s) => (kind === "nam" ? s.namAt : s.irAt));
  const light = useFw((s) => s.namLight);
  const canRename = (buildOf(useFw((s) => s.version)) ?? 0) >= 139;
  // (what is gone isn't ticked any more)
  useEffect(() => setTicked((t) => t && new Set([...t].filter((i) => slots[i]))), [slots]);

  const thing = (slot: number) => ({ what: kind, num: slot, name: slots[slot] ?? "", presets: slotPresets(uses, kind, slot) });
  const pick = async (into: number | null) => {
    const paths = await pickFiles(kind, into == null);
    if (paths.length === 1) setDialog({ type: "import", slot: into, path: paths[0] });
    else if (paths.length) fwJob({ type: "previewPacks", paths });
  };
  const usedIn = (entries: number[]) => {
    if (!uses) return null;
    const p = [...new Set(entries.flatMap((i) => slotPresets(uses, kind, i) ?? []))].sort((a, b) => a - b);
    return p.length ? `Used in ${presetList(p)}` : "Not in a preset";
  };
  const takes = (entries: number[]) => {
    const n = entries.reduce((n, i) => n + slotTakes(at[i]), 0);
    return n ? size(n) : null;
  };
  const sub = (...parts: (string | null | false)[]) => parts.filter(Boolean).join(" · ");

  /** What can be done with an amp, or with one of its variants. */
  const actions = (entries: number[], whole: boolean): MenuItem[] => {
    const one = entries.length === 1 ? entries[0] : null;
    const hint = canRename ? undefined : "Renaming needs Open Stomp build 139 or later";
    return [
      { label: "Rename…", icon: <PencilSimpleIcon size={15} />, disabled: busy || !canRename, hint, onSelect: () => setDialog({ type: "names", group: false, items: entries.map((slot) => ({ slot, name: slots[slot]! })) }) },
      ...(one != null
        ? [
            { label: "Replace with a File…", icon: <SwapIcon size={15} />, disabled: busy, onSelect: () => void pick(one) },
            ...(kind === "nam" && light[one] === false ? [{ label: "Make Fitted Filter", icon: <FunnelSimpleIcon size={15} />, disabled: busy, hint: "A lighter version of the model, made on this computer", onSelect: () => fwJob({ type: "makeLight", slot: one }) }] : []),
          ]
        : []),
      { label: whole && one == null ? `Delete All ${entries.length}…` : "Delete…", icon: <TrashIcon size={15} />, disabled: busy, onSelect: () => void deleteThings(entries.map(thing)) },
    ];
  };
  const more = (name: string, entries: number[], whole: boolean) => (
    <button
      className="icon-button fw-amp-more"
      aria-haspopup="menu"
      aria-label={`Actions for ${name}`}
      title="Rename, replace, delete"
      onClick={(e) => {
        const r = e.currentTarget.getBoundingClientRect();
        setMenu({ x: r.right - 200, y: r.bottom + 4, items: actions(entries, whole) });
      }}
    >
      <DotsThreeIcon size={20} weight="bold" />
    </button>
  );
  const tick = (entries: number[], name: string) => {
    const on = entries.filter((i) => ticked?.has(i)).length;
    return (
      <input
        type="checkbox"
        className="fw-amp-tick"
        aria-label={`Select ${name}`}
        checked={on === entries.length}
        ref={(e) => void (e && (e.indeterminate = on > 0 && on < entries.length))}
        onChange={(e) => {
          const n = new Set(ticked);
          entries.forEach((i) => (e.target.checked ? n.add(i) : n.delete(i)));
          setTicked(n);
        }}
      />
    );
  };
  const filter = (i: number) => kind === "nam" && light[i] === true && "Fitted filter";

  const amp = (m: Model) => {
    const entries = m.variants.map((v) => v.entry);
    const first = entries[0];
    const single = entries.length === 1;
    const key = `m:${m.name}`;
    // (one found by a variant's name shows it)
    const shown = !single && (open.has(key) || (q !== "" && !m.name.toLowerCase().includes(q.toLowerCase())));
    const about = single
      ? sub(m.grouped && m.variants[0].variant, !noLimit(slots) && `Slot ${first + 1}`, usedIn(entries), filter(first), takes(entries))
      : sub(`${entries.length} variants`, usedIn(entries), takes(entries));
    const text = (
      <>
        <span className="fw-amp-caret" aria-hidden>
          {!single && (shown ? <CaretDownIcon size={13} weight="bold" /> : <CaretRightIcon size={13} weight="bold" />)}
        </span>
        <span className="fw-amp-text">
          <span className="fw-amp-name" title={m.name}>
            {m.name}
          </span>
          <span className="fw-amp-sub">{about}</span>
        </span>
      </>
    );
    return (
      <li key={`${key}:${first}`} className="fw-amp">
        <div className="fw-amp-row">
          {ticked && tick(entries, m.name)}
          {single ? (
            <span className="fw-amp-main">{text}</span>
          ) : (
            <button className="fw-amp-main" aria-expanded={shown} onClick={() => toggle(key)}>
              {text}
            </button>
          )}
          {!ticked && more(m.name, entries, true)}
        </div>
        {shown && (
          <ol className="fw-amp-variants">
            {m.variants.map((v) => (
              <li key={v.entry} className="fw-amp-row">
                {ticked && tick([v.entry], v.variant)}
                <span className="fw-amp-main">
                  <span className="fw-amp-text">
                    <span className="fw-amp-name" title={v.name}>
                      {v.variant}
                    </span>
                    <span className="fw-amp-sub">{sub(!noLimit(slots) && `Slot ${v.entry + 1}`, usedIn([v.entry]), filter(v.entry), takes([v.entry]))}</span>
                  </span>
                </span>
                {!ticked && more(v.variant, [v.entry], false)}
              </li>
            ))}
          </ol>
        )}
      </li>
    );
  };
  const chosen = ticked ? [...ticked].sort((a, b) => a - b) : [];
  return (
    <section className="fw-amps" aria-label={kind === "nam" ? "Amp models" : "Cabinet IRs"}>
      <header className="fw-amps-head">
        <div>
          <h3>{kind === "nam" ? "Amp Models" : "Cabinet IRs"}</h3>
          <p>{slots.length ? usedText(slots, WHAT[kind]) : "Reading the list…"}</p>
        </div>
        {used > 0 && (
          <button className="button button-small button-quiet" aria-pressed={ticked != null} onClick={() => setTicked(ticked ? null : new Set())}>
            {ticked ? (
              "Done"
            ) : (
              <>
                <CheckSquareIcon size={15} /> Select
              </>
            )}
          </button>
        )}
        <button className="button button-small" disabled={busy || !slots.length} title={kind === "nam" ? "Save .nam files from this computer on the pedal" : "Save WAV files from this computer on the pedal"} onClick={() => void pick(null)}>
          <TrayArrowDownIcon size={15} /> Import {kind === "nam" ? "Model" : "IR"}…
        </button>
      </header>
      {slots.length > 0 && list.length === 0 && (
        <p className="fw-amps-none">{q ? `No ${WHAT[kind]} matches “${q}”.` : kind === "nam" ? "No models yet. Import a .nam file, a pack, or pick one from TONE3000." : "No IRs yet. Import a WAV file, a pack, or pick one from TONE3000."}</p>
      )}
      <ol className="fw-amps-list">{list.map(amp)}</ol>
      {ticked && (
        <div className="fw-picked" role="group" aria-label="Selected">
          <span aria-live="polite">
            <b>{chosen.length} selected</b>
            {takes(chosen) && ` · ${takes(chosen)}`}
          </span>
          <button className="button button-small" disabled={busy || chosen.length < 2 || !canRename} title={`Put them under one ${OWNER[kind].toLowerCase()}, as its variants`} onClick={() => setDialog({ type: "names", group: true, items: chosen.map((slot) => ({ slot, name: slots[slot]! })) })}>
            <FoldersIcon size={14} /> Group…
          </button>
          <button className="button button-small button-danger" disabled={busy || !chosen.length} onClick={() => void deleteThings(chosen.map(thing)).then((yes) => yes && setTicked(null))}>
            <TrashIcon size={14} /> Delete
          </button>
        </div>
      )}
      {/* under the list, so both lists start at the same height */}
      {kind === "nam" && used > 0 && <FittedFilterNote />}
      {menu && <Menu {...menu} onClose={() => setMenu(null)} />}
      {dialog?.type === "names" && (
        <NamesDialog
          kind={kind}
          items={dialog.items}
          group={dialog.group}
          onClose={() => {
            setDialog(null);
            if (dialog.group) setTicked(null);
          }}
        />
      )}
      {dialog?.type === "import" && <ImportDialog kind={kind} slot={dialog.slot} path={dialog.path} onClose={() => setDialog(null)} />}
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
  const nam = useFw((s) => s.namSlots);
  const ir = useFw((s) => s.irSlots);
  const busy = useFw((s) => s.busy != null);
  if (!pv) return null;
  const close = () => fwJob({ type: "closePreview" });
  // (without a limit on how many, a number says nothing)
  const slotName = (kind: FwKind, slot: number | null | undefined, at: string, free: string) => (noLimit(kind === "nam" ? nam : ir) ? free : `${at} ${two(slot ?? 0)}`);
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
                  ? `${slotName(it.kind, it.slot, "→ slot", "new")}`
                  : it.action === "skip"
                    ? `${slotName(it.kind, it.slot, "already in slot", "already on the pedal")}`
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
  // build 195: everything shares one storage
  const free = useFw((s) => s.room?.free ?? null);
  const [namCount, irCount] = [nam, ir].map((s) => (s.length ? models(s).length : null));
  // (no side panel to choose them in: everything)
  const onPage = useOnPage();
  const [q, show] = [query, onPage ? null : only];
  const found = (kind: FwKind, slots: (string | null)[]) => (show && show !== kind ? 0 : matching(models(slots), q).length);
  useAnnounceFound(q, found("nam", nam) + found("ir", ir), "match", "matches");
  return (
    <div className="fw-page">
      <SideContent title="Models & IRs">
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
            The amps and cabs on your pedal, each with its variants: gain settings, microphones, cabs.{" "}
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
              const f = await pickOne();
              if (f) fwJob({ type: "import", kind: f.kind, slot: null, path: f.path, name: null });
            }}
          >
            <PlayIcon size={15} /> Try a File…
          </button>
        </div>
      </header>
      <div className="list-tools">
        <ListSearch value={query} label="Search models and IRs" onChange={setQuery} />
        {free != null && (
          <button className="link" title="What is on the pedal, by size" onClick={() => openManage()}>
            {size(free)} free
          </button>
        )}
      </div>
      <div className="fw-amps-grid">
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
