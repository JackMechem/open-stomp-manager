// The Models popup: the pedal's ten user amp slots (NAM models) and ten cab slots (IRs). Import and Rename
// open over it and come back to it when they close.

import { ArrowSquareOutIcon, PencilSimpleIcon, TrayArrowDownIcon } from "@phosphor-icons/react";
import { openLink, useEditable, useStore } from "../store";
import { DOCS } from "../text";
import type { Slot, SlotKind } from "../types";
import { closeDialog, openDialog } from "../ui";
import { Modal } from "./Modal";
import { ReadOnlyNote } from "./Tools";
import "./Models.css";

const BACK = { kind: "models" } as const;

function SlotRow({ kind, index, slot, editable }: { kind: SlotKind; index: number; slot: Slot; editable: boolean }) {
  const what = kind === "amp" ? "NAM model" : "IR";
  // (twenty rows of the same buttons: a screen reader hears which one it is on)
  const which = `slot ${index + 1}${slot.inUse ? `, ${slot.inUse}` : ""}`;
  return (
    <li className={`slot ${slot.inUse ? "" : "slot-empty"}`}>
      <span className="slot-number">{String(index + 1).padStart(2, "0")}</span>
      <span className="slot-name" title={slot.inUse ?? undefined}>
        {slot.inUse ?? (slot.name == null ? "–" : "Empty")}
      </span>
      <span className="slot-actions">
        <button
          className="button button-small button-quiet"
          disabled={!slot.inUse || !editable}
          aria-label={`Rename ${what} ${which}`}
          title={!editable ? "Connect to the pedal to rename" : undefined}
          onClick={() => openDialog({ kind: "rename", slotKind: kind, slot: index, name: slot.inUse ?? "", back: BACK })}
        >
          <PencilSimpleIcon size={14} /> Rename
        </button>
        <button
          className="button button-small button-quiet slot-import"
          disabled={!editable}
          aria-label={slot.inUse ? `Replace ${what} in ${which}` : `Import ${what} into ${which}`}
          title={editable ? `Import a ${what} into slot ${index + 1}` : "Connect to the pedal to import"}
          onClick={() => openDialog({ kind: "import", slotKind: kind, slot: index, back: BACK })}>
          <TrayArrowDownIcon size={14} /> {slot.inUse ? "Replace…" : "Import…"}
        </button>
      </span>
    </li>
  );
}

function SlotList({ kind }: { kind: SlotKind }) {
  const slots = useStore((s) => (kind === "amp" ? s.sections.device?.userAmps : s.sections.device?.userIrs));
  const editable = useEditable();
  const used = slots?.filter((s) => s.inUse).length ?? 0;
  return (
    <section className="slots" aria-label={kind === "amp" ? "Amp models" : "Cabinet IRs"}>
      <header className="slots-head">
        <div>
          <h2 className="section-title">{kind === "amp" ? "Amp Models" : "Cabinet IRs"}</h2>
          <p className="slots-sub">
            {kind === "amp" ? "NAM captures, played by the Amp block's User Amp models" : "Impulse responses, played by the Cab block's User IR models"}
          </p>
        </div>
        {slots && <span className="slots-count">{used} of 10 slots used</span>}
      </header>
      {slots ? (
        <ol className="slot-list">
          {slots.map((slot, i) => (
            <SlotRow key={i} kind={kind} index={i} slot={slot} editable={editable} />
          ))}
        </ol>
      ) : (
        <p className="slots-none">Connect your pedal to see these slots.</p>
      )}
    </section>
  );
}

export default function Models() {
  return (
    <Modal title="Models & IRs" onClose={closeDialog} className="models">
      <ReadOnlyNote />
      <p className="models-intro">
        Your own amp captures and cabinet impulse responses, stored on the pedal. Importing converts the file for the pedal
        first; a NAM model takes about a minute.{" "}
        <button className="link" onClick={() => openLink(`${DOCS}nam-and-irs`)}>
          Guide to Models &amp; IRs <ArrowSquareOutIcon size={13} />
        </button>
      </p>
      <div className="models-grid">
        <SlotList kind="amp" />
        <SlotList kind="ir" />
      </div>
    </Modal>
  );
}
