import { useEffect } from "react";
import { savingPreset } from "../announce";
import { send, useReadOnlyReason, useStore } from "../store";
import { openDialog } from "../ui";
import Slider from "./Slider";
import "./CurrentPreset.css";

/** The active preset's name, whether it has unsaved changes, saving and its volume. */
export default function CurrentPreset() {
  const presets = useStore((s) => s.sections.presets);
  const live = useStore((s) => s.sections.live);
  const canEdit = useStore((s) => s.sections.conn?.canEditSound ?? false);
  const readOnly = useReadOnlyReason();
  const flash = useStore((s) => s.flashes.preset ?? 0);
  const current = presets?.current ?? null;
  const item = current == null ? undefined : presets?.items[current];
  const name = live?.known && live.name ? live.name : (item?.name ?? "");
  const saveName = live?.name || item?.name || "";
  const modified = presets?.modified ?? false;
  const canSave = canEdit && modified && current != null;

  const save = () => {
    if (!canSave) return;
    savingPreset(current);
    send({ type: "savePreset", slot: current, name: saveName });
  };

  // Ctrl+S (⌘S) saves the changes into the active preset
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") {
        e.preventDefault();
        save();
      }
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  });

  if (current == null || !item) return null;

  return (
    <header className="current">
      {flash > 0 && <span key={flash} className="flash" />}
      <div className="current-main">
        <div className="current-meta">
          <span className="current-label">{item.label}</span>
          {modified && (
            <span className="current-unsaved">
              <span className="current-dot" /> Unsaved changes
            </span>
          )}
          {readOnly && <span className="current-readonly">{readOnly}</span>}
        </div>
        <h1 className="current-name">{name || "Untitled"}</h1>
        {/* the preset's own level, with its other properties under the name */}
        <div className="current-volume-row">
          <Slider label="Preset Volume" value={live?.known ? live.volume : null} disabled={!canEdit} onChange={(v) => send({ type: "setVolume", value: v })} />
        </div>
      </div>
      <div className="current-side">
        <div className="current-actions">
          <button className="button" disabled={!canEdit} title={readOnly ?? "Save these settings as a preset, in any place"} onClick={() => openDialog({ kind: "save", slot: current, name: saveName })}>
            Save As…
          </button>
          {/* nothing to save: only marked so, as a disabled button would drop the focus right after saving */}
          <button className={`button ${modified ? "button-primary" : ""}`} disabled={!canEdit} aria-disabled={!canSave || undefined} title={readOnly ?? (modified ? `Save the changes into ${item.label} (Ctrl+S)` : "No changes to save")} onClick={save}>
            Save
          </button>
        </div>
      </div>
    </header>
  );
}
