// Custom firmware (private): the pedal's 100 presets beside the editor (click to load; right-click or ⋯ to save
// the current sound there, rename or delete), and the Save / Rename dialog. Presets are 1..100 on the pedal,
// 0-based here and in the jobs.

import { DotsThreeIcon, FloppyDiskIcon, MagnifyingGlassIcon, PencilSimpleIcon, TrashIcon } from "@phosphor-icons/react";
import { useEffect, useRef, useState } from "react";
import { fwJob, num, setFwUi, useFw, useFwStatus, useFwUi, type FwDialog } from "../fw";
import { PRESET_NAME_MAX, PRESETS } from "../fwParams";
import Menu from "./Menu";
import { Message, Modal } from "./Modal";
import "./PresetList.css";

const label = (i: number) => `P${String(i + 1).padStart(2, "0")}`;
const isAscii = (s: string) => /^[\x20-\x7e]*$/.test(s);

function matches(i: number, name: string | null, query: string) {
  const q = query.trim().toLowerCase();
  if (!q) return true;
  const n = q.replace(/^p/, "");
  if (/^\d+$/.test(n)) return Number(n) === i + 1;
  return (name ?? "").toLowerCase().includes(q);
}

export default function FwPresets() {
  const presets = useFw((s) => s.presets);
  const busy = useFw((s) => s.busy != null);
  const f = useFwStatus();
  const current = (num(f, "preset") ?? 0) - 1;
  const edited = f.edited === "1";
  const [query, setQuery] = useState("");
  const [menu, setMenu] = useState<{ i: number; x: number; y: number } | null>(null);
  const currentRef = useRef<HTMLButtonElement>(null);
  const search = useRef<HTMLInputElement>(null);
  const read = presets.length === PRESETS;

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "f") {
        e.preventDefault();
        search.current?.focus();
        search.current?.select();
      }
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, []);
  useEffect(() => {
    currentRef.current?.scrollIntoView({ block: "nearest", behavior: "smooth" });
  }, [current]);

  const name = (i: number) => presets[i] ?? null;
  const items = Array.from({ length: PRESETS }, (_, i) => i).filter((i) => matches(i, name(i), query));
  const load = (i: number) => {
    if (i === current || busy || !name(i)) return;
    if (edited && !window.confirm(`Load ${label(i)} “${name(i)}”? The changes to the current sound aren't saved.`)) return;
    fwJob({ type: "loadPreset", preset: i });
  };
  const menuItems = (i: number) => [
    {
      label: "Save Current Sound Here…",
      icon: <FloppyDiskIcon size={15} />,
      disabled: busy,
      onSelect: () => setFwUi({ dialog: { kind: "save", preset: i, name: name(i) ?? (current >= 0 ? (name(current) ?? "") : "") } }),
    },
    {
      label: "Rename…",
      icon: <PencilSimpleIcon size={15} />,
      disabled: busy || !name(i),
      hint: "An empty preset has no name",
      onSelect: () => setFwUi({ dialog: { kind: "rename", preset: i, name: name(i) ?? "" } }),
    },
    {
      label: "Delete",
      icon: <TrashIcon size={15} />,
      disabled: busy || !name(i),
      hint: "Already empty",
      onSelect: () => window.confirm(`Delete ${label(i)} “${name(i)}”? This can't be undone.`) && fwJob({ type: "deletePreset", preset: i }),
    },
  ];

  return (
    <aside className="presets">
      <div className="presets-head">
        <h2 className="presets-title">Presets</h2>
        <label className="preset-search">
          <MagnifyingGlassIcon size={15} />
          <input
            ref={search}
            placeholder="Search presets"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Escape") setQuery("");
              if (e.key === "Enter" && items[0] != null) load(items[0]);
            }}
          />
        </label>
      </div>
      <ol className="preset-items">
        {items.map((i) => {
          const active = i === current;
          const n = name(i);
          return (
            <li
              key={i}
              className={`preset-row ${active ? "preset-active" : ""}`}
              onContextMenu={(e) => {
                e.preventDefault();
                setMenu({ i, x: e.clientX, y: e.clientY });
              }}
            >
              <button
                ref={active ? currentRef : undefined}
                className="preset"
                aria-current={active || undefined}
                disabled={busy || !n}
                title={n ? undefined : "Empty: save a sound here from its ⋯ menu"}
                onClick={() => load(i)}
              >
                <span className="preset-label">{label(i)}</span>
                <span className={`preset-name ${n ? "" : "faint"}`}>{read ? n || "Empty" : "…"}</span>
                {active && edited && <span className="preset-modified" title="Edited, not saved" />}
              </button>
              <button
                className="preset-more"
                title="More"
                aria-label={`More for ${label(i)}`}
                onClick={(e) => {
                  const r = e.currentTarget.getBoundingClientRect();
                  setMenu({ i, x: r.left, y: r.bottom + 4 });
                }}
              >
                <DotsThreeIcon size={18} weight="bold" />
              </button>
            </li>
          );
        })}
        {items.length === 0 && <li className="preset-none">No preset matches “{query.trim()}”</li>}
      </ol>
      {menu && <Menu x={menu.x} y={menu.y} items={menuItems(menu.i)} onClose={() => setMenu(null)} />}
    </aside>
  );
}

/** Save the current sound (Save As) or rename a preset. */
export function FwPresetDialog() {
  const dialog = useFwUi((s) => s.dialog);
  if (!dialog) return null;
  return <PresetDialog key={`${dialog.kind}${dialog.preset}`} dialog={dialog} />;
}

function PresetDialog({ dialog }: { dialog: FwDialog }) {
  const presets = useFw((s) => s.presets);
  const connected = useFw((s) => s.connected);
  const current = (num(useFwStatus(), "preset") ?? 0) - 1;
  const [name, setName] = useState(dialog.name);
  const [preset, setPreset] = useState(dialog.preset);
  const close = () => setFwUi({ dialog: null });
  const save = dialog.kind === "save";
  const target = presets[preset] ?? null;
  const ok = connected && (save || name.trim() !== "");
  const submit = () => {
    if (!ok) return;
    if (save) fwJob({ type: "savePreset", preset, name: name.trim() });
    else fwJob({ type: "renamePreset", preset, name: name.trim() });
    close();
  };
  return (
    <Modal title={save ? "Save Preset" : `Rename ${label(dialog.preset)}`} onClose={close}>
      <form
        className="form"
        onSubmit={(e) => {
          e.preventDefault();
          submit();
        }}
      >
        <label className="field">
          Name
          <input autoFocus maxLength={PRESET_NAME_MAX} value={name} onChange={(e) => setName(e.target.value)} />
        </label>
        {save && (
          <label className="field">
            Preset
            <select value={preset} onChange={(e) => setPreset(Number(e.target.value))}>
              {Array.from({ length: PRESETS }, (_, i) => (
                <option key={i} value={i}>
                  {label(i)} {presets[i] ?? "(empty)"}
                </option>
              ))}
            </select>
          </label>
        )}
        {!isAscii(name) && <Message tone="bad">Only plain ASCII characters can be stored; others become “?”.</Message>}
        {save && name.trim() === "" && (
          <Message tone="dim">Without a name the pedal keeps the loaded preset's name (or the target's, else “Preset {preset + 1}”).</Message>
        )}
        {save && preset !== current && target && (
          <Message tone="warn">
            This overwrites {label(preset)} “{target}”.
          </Message>
        )}
        {!connected && <Message tone="dim">The pedal is not connected.</Message>}
        <footer>
          <button type="button" className="button" onClick={close}>
            Cancel
          </button>
          <button type="submit" className="button button-primary" disabled={!ok}>
            {save ? "Save" : "Rename"}
          </button>
        </footer>
      </form>
    </Modal>
  );
}
