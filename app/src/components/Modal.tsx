import { CheckCircleIcon, WarningIcon, XCircleIcon, XIcon } from "@phosphor-icons/react";
import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { announce } from "../announce";
import { focusLost, focusPage } from "../focus";
import "./Modal.css";

interface Props {
  title: string;
  onClose: () => void;
  /** Extra class on the dialog box, for its size. */
  className?: string;
  /** Leave out the title bar; the content brings its own title and close button. */
  bare?: boolean;
  /** The id of the text a screen reader reads with the title when it opens. */
  describedBy?: string;
  children: React.ReactNode;
}

const FOCUSABLE = 'a[href], button:not(:disabled), input:not(:disabled), select:not(:disabled), textarea:not(:disabled), [tabindex]:not([tabindex="-1"])';

/** For each open dialog, where its focus came from: the control, then, when that is in a dialog this one replaces (Import
 *  opened from Models), where that dialog's came from. */
const origins = new WeakMap<Element, HTMLElement[]>();
function originsNow(): HTMLElement[] {
  const el = document.activeElement as HTMLElement | null;
  if (!el || el === document.body) return [];
  const from = el.closest(".modal");
  return [el, ...((from && origins.get(from)) ?? [])];
}
/** The first of `places` still there that takes the focus, else the page's heading. */
function focusBack(places: HTMLElement[]) {
  for (const el of places) {
    if (el.isConnected) el.focus();
    if (!focusLost()) return;
  }
  focusPage();
}
/** Is this the dialog on top (a tool popup can open over another)? */
function isTop(el: HTMLElement | null) {
  const all = document.querySelectorAll(".modal");
  return el != null && all[all.length - 1] === el;
}

/** A dialog over the app. Escape or a click outside closes it; focus starts inside, stays inside (Tab wraps round),
 *  and comes back after. Drawn into <body> (a portal), so the page it is opened from can't size or clip it: the
 *  Install page's `.install > *` max-width once cut the backdrop to 920 px and moved the dialog off centre. */
export function Modal({ title, onClose, className = "", bare = false, describedBy, children }: Props) {
  const box = useRef<HTMLDivElement>(null);
  // where the focus goes back to: taken while drawing, before a field in here with autoFocus takes it
  const [before] = useState(originsNow);
  useEffect(() => {
    const el = box.current;
    if (el) origins.set(el, before);
    // the first field if there is one, else the dialog itself
    if (!el?.contains(document.activeElement)) el?.focus();
    // (after the page has changed: only when the dialog is really gone and nothing else took the focus)
    return () => queueMicrotask(() => !el?.isConnected && focusLost() && focusBack(before));
  }, [before]);
  // the focused control went away with what the dialog showed before (Import, once the import runs): the focus stays in
  // the dialog, not at the top of the page behind it
  useEffect(() => {
    if (focusLost() && isTop(box.current)) box.current?.focus();
  });
  useEffect(() => {
    // only the dialog on top closes (a tool popup can open over another dialog)
    const esc = (e: KeyboardEvent) => {
      if (!isTop(box.current)) return;
      if (e.key === "Escape") onClose();
      else if (e.key === "Tab" && box.current) {
        // keep Tab inside the dialog: from the last control to the first, and back
        const items = [...box.current.querySelectorAll<HTMLElement>(FOCUSABLE)].filter((el) => el.offsetParent !== null);
        if (items.length === 0) return e.preventDefault();
        const first = items[0];
        const last = items[items.length - 1];
        const at = document.activeElement;
        if (e.shiftKey && (at === first || at === box.current || !box.current.contains(at))) {
          e.preventDefault();
          last.focus();
        } else if (!e.shiftKey && (at === last || !box.current.contains(at))) {
          e.preventDefault();
          first.focus();
        }
      }
    };
    document.addEventListener("keydown", esc);
    return () => document.removeEventListener("keydown", esc);
  }, [onClose]);
  return createPortal(
    <div className="overlay" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className={`modal ${className}`} role="dialog" aria-modal="true" aria-label={title} aria-describedby={describedBy} tabIndex={-1} ref={box}>
        {!bare && (
          <header className="modal-head">
            <h2>{title}</h2>
            <CloseButton onClose={onClose} />
          </header>
        )}
        {children}
      </div>
    </div>,
    document.body,
  );
}

export function CloseButton({ onClose }: { onClose: () => void }) {
  return (
    <button className="icon-button" onClick={onClose} title="Close" aria-label="Close">
      <XIcon size={17} />
    </button>
  );
}

/** A line of feedback in a dialog: a warning, an error, a success or a plain note. All but the notes are told to screen
 *  readers when they appear or change; `announced` false: something else already says it. */
export function Message({ tone, announced = tone !== "dim", children }: { tone: "warn" | "bad" | "good" | "dim"; announced?: boolean; children: React.ReactNode }) {
  const line = useRef<HTMLParagraphElement>(null);
  const last = useRef("");
  useEffect(() => {
    const text = line.current?.textContent ?? "";
    if (!announced || text === last.current || !line.current?.closest(".modal")) return;
    last.current = text;
    announce(text, tone === "bad");
  });
  const Icon = { warn: WarningIcon, bad: XCircleIcon, good: CheckCircleIcon, dim: null }[tone];
  return (
    <p ref={line} className={`message message-${tone}`}>
      {Icon && <Icon size={16} weight="bold" />}
      {children}
    </p>
  );
}
