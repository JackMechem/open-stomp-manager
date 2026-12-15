import { CheckCircleIcon, WarningIcon, XCircleIcon, XIcon } from "@phosphor-icons/react";
import { useEffect, useRef } from "react";
import { createPortal } from "react-dom";
import "./Modal.css";

interface Props {
  title: string;
  onClose: () => void;
  /** Extra class on the dialog box, for its size. */
  className?: string;
  /** Leave out the title bar; the content brings its own title and close button. */
  bare?: boolean;
  children: React.ReactNode;
}

const FOCUSABLE = 'a[href], button:not(:disabled), input:not(:disabled), select:not(:disabled), textarea:not(:disabled), [tabindex]:not([tabindex="-1"])';

/** A dialog over the app. Escape or a click outside closes it; focus starts inside, stays inside (Tab wraps round),
 *  and comes back after. Drawn into <body> (a portal), so the page it is opened from can't size or clip it: the
 *  Install page's `.install > *` max-width once cut the backdrop to 920 px and moved the dialog off centre. */
export function Modal({ title, onClose, className = "", bare = false, children }: Props) {
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const before = document.activeElement as HTMLElement | null;
    // the first field if there is one, else the dialog itself
    if (!box.current?.contains(document.activeElement)) box.current?.focus();
    return () => before?.focus?.();
  }, []);
  useEffect(() => {
    // only the dialog on top closes (a tool popup can open over another dialog)
    const esc = (e: KeyboardEvent) => {
      const all = document.querySelectorAll(".modal");
      if (all[all.length - 1] !== box.current) return;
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
      <div className={`modal ${className}`} role="dialog" aria-modal="true" aria-label={title} tabIndex={-1} ref={box}>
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

/** A line of feedback in a dialog: a warning, an error, a success or a plain note. */
export function Message({ tone, children }: { tone: "warn" | "bad" | "good" | "dim"; children: React.ReactNode }) {
  const Icon = { warn: WarningIcon, bad: XCircleIcon, good: CheckCircleIcon, dim: null }[tone];
  return (
    <p className={`message message-${tone}`}>
      {Icon && <Icon size={16} weight="bold" />}
      {children}
    </p>
  );
}
