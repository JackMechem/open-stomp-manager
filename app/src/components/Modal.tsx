import { CheckCircleIcon, WarningIcon, XCircleIcon, XIcon } from "@phosphor-icons/react";
import { useEffect, useRef } from "react";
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

/** A dialog over the app. Escape or a click outside closes it; focus starts inside and comes back after. */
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
      if (e.key === "Escape" && all[all.length - 1] === box.current) onClose();
    };
    document.addEventListener("keydown", esc);
    return () => document.removeEventListener("keydown", esc);
  }, [onClose]);
  return (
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
    </div>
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
