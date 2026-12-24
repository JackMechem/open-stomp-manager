import { CaretDownIcon } from "@phosphor-icons/react";
import { useEffect, useId, useRef, useState } from "react";
import "./ModelPicker.css";

export interface PickItem {
  value: number;
  label: string;
  /** Shown before the label (a slot number). */
  number?: string;
  disabled?: boolean;
}

interface Props {
  /** What is being picked, for screen readers: "Amp model". */
  name: string;
  items: PickItem[];
  value: number | null;
  /** What the button shows (else the selected item's label). */
  text?: string;
  disabled: boolean;
  small?: boolean;
  onPick: (value: number) => void;
}

/** Letters typed within this long of each other are one word to look for. */
const TYPE_MS = 700;
const PAGE = 10;

/**
 * A name that opens a list to pick from (a block's model or type, a slot, an EQ preset). On the keyboard a listbox: the
 * list takes the focus when it opens; the arrows, Page Up / Down, Home, End and typing a name move; Enter or Space
 * picks; Escape closes; the focus goes back to the button.
 */
export default function Picker({ name, items, value, text, disabled, small, onPick }: Props) {
  const [open, setOpen] = useState(false);
  /** The item the keyboard is on. */
  const [at, setAt] = useState(-1);
  const root = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const list = useRef<HTMLUListElement>(null);
  const typed = useRef({ text: "", when: 0 });
  const id = useId();
  const selected = items.findIndex((i) => i.value === value);

  const show = () => {
    setAt(selected >= 0 ? selected : items.findIndex((i) => !i.disabled));
    setOpen(true);
  };
  const close = () => {
    setOpen(false);
    button.current?.focus();
  };
  const pick = (i: number) => {
    const it = items[i];
    if (!it || it.disabled) return;
    close();
    if (it.value !== value) onPick(it.value);
  };

  useEffect(() => {
    if (!open) return;
    list.current?.focus({ preventScroll: true });
    list.current?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: "center" });
    const outside = (e: MouseEvent) => !root.current?.contains(e.target as Node) && setOpen(false);
    document.addEventListener("mousedown", outside);
    return () => document.removeEventListener("mousedown", outside);
  }, [open]);
  useEffect(() => {
    if (open && at >= 0) document.getElementById(`${id}-${at}`)?.scrollIntoView({ block: "nearest" });
  }, [open, at, id]);

  /** The nearest item that can be picked from `from`, going `step`; else the last one passed on the way there. */
  const move = (from: number, step: 1 | -1) => {
    const back = (i: number, s: number): number => (i < 0 || i >= items.length ? -1 : items[i].disabled ? back(i + s, s) : i);
    const start = Math.max(0, Math.min(items.length - 1, from));
    const found = back(start, step);
    setAt(found >= 0 ? found : back(start, -step));
  };
  const find = (letter: string) => {
    const t = typed.current;
    t.text = Date.now() - t.when < TYPE_MS ? t.text + letter : letter;
    t.when = Date.now();
    // one letter again and again goes through the names that start with it
    const word = [...t.text].every((c) => c === t.text[0]) ? t.text[0] : t.text;
    const first = word.length === 1 ? at + 1 : Math.max(0, at);
    for (let k = 0; k < items.length; k++) {
      const i = (first + k) % items.length;
      if (!items[i].disabled && items[i].label.toLowerCase().startsWith(word)) return setAt(i);
    }
  };
  const onKey = (e: React.KeyboardEvent) => {
    if (e.key === "Tab") return close(); // (then Tab goes on from the button)
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    if (e.key === "ArrowDown") move(at + 1, 1);
    else if (e.key === "ArrowUp") move(at - 1, -1);
    else if (e.key === "PageDown") move(at + PAGE, 1);
    else if (e.key === "PageUp") move(at - PAGE, -1);
    else if (e.key === "Home") move(0, 1);
    else if (e.key === "End") move(items.length - 1, -1);
    else if (e.key === "Enter" || (e.key === " " && Date.now() - typed.current.when >= TYPE_MS)) pick(at);
    else if (e.key === "Escape") close();
    else if (e.key.length === 1) find(e.key.toLowerCase());
    else return;
    e.preventDefault();
    e.stopPropagation(); // (Escape closes the list, not the dialog it is in)
  };

  const shown = text ?? items[selected]?.label ?? "—";
  return (
    <div className={`picker ${small ? "fw-picker-small" : ""}`} ref={root}>
      <button
        ref={button}
        className="picker-button"
        disabled={disabled}
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-controls={open ? `${id}-list` : undefined}
        aria-label={shown === name ? undefined : `${name}: ${shown}`}
        onClick={() => (open ? close() : show())}
        onKeyDown={(e) => {
          if (open || (e.key !== "ArrowDown" && e.key !== "ArrowUp")) return;
          e.preventDefault();
          show();
        }}
      >
        {shown}
        {!disabled && <CaretDownIcon size={small ? 12 : 14} weight="bold" />}
      </button>
      {open && (
        <ul
          ref={list}
          id={`${id}-list`}
          className="picker-list"
          role="listbox"
          aria-label={name}
          tabIndex={-1}
          aria-activedescendant={at >= 0 ? `${id}-${at}` : undefined}
          onKeyDown={onKey}
          onBlur={(e) => !root.current?.contains(e.relatedTarget) && document.hasFocus() && setOpen(false)}
        >
          {items.map((it, i) => (
            <li
              key={it.value}
              id={`${id}-${i}`}
              role="option"
              aria-selected={i === selected}
              aria-disabled={it.disabled || undefined}
              className={`picker-item ${i === selected ? "picker-on" : ""} ${i === at ? "picker-at" : ""}`}
              onClick={() => pick(i)}
            >
              {it.number != null && <span className="picker-number">{it.number}</span>}
              {it.label}
            </li>
          ))}
          {items.length === 0 && (
            <li className="fw-picker-empty" role="option" aria-disabled aria-selected={false}>
              Nothing saved yet
            </li>
          )}
        </ul>
      )}
    </div>
  );
}
