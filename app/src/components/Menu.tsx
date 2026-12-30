import { useEffect, useLayoutEffect, useRef, useState } from "react";
import "./Menu.css";

export interface MenuItem {
  label: string;
  icon?: React.ReactNode;
  disabled?: boolean;
  /** Why it's disabled, shown on hover and read by screen readers. */
  hint?: string;
  onSelect: () => void;
}

interface Props {
  /** Where to open: the pointer for a right-click, the button's corner otherwise. */
  x: number;
  y: number;
  items: MenuItem[];
  onClose: () => void;
}

/** A small menu of actions, kept inside the window; arrow keys move, Enter picks, Escape closes. */
export default function Menu({ x, y, items, onClose }: Props) {
  const ref = useRef<HTMLDivElement>(null);
  // the button it was opened from: the focus goes back there when the menu closes
  const [opener] = useState(() => document.activeElement as HTMLElement | null);
  const [pos, setPos] = useState({ left: x, top: y });

  const close = () => {
    // before anything else opens, so a dialog opened from an item goes back to the button too
    if (ref.current?.contains(document.activeElement)) opener?.focus();
    onClose();
  };

  useLayoutEffect(() => {
    const r = ref.current!.getBoundingClientRect();
    setPos({ left: Math.min(x, window.innerWidth - r.width - 8), top: Math.min(y, window.innerHeight - r.height - 8) });
    // the first that works; with none, the first: what the menu has, and why not now, can still be read
    const buttons = [...ref.current!.querySelectorAll<HTMLButtonElement>("button")];
    (buttons.find((b) => b.ariaDisabled !== "true") ?? buttons[0])?.focus();
  }, [x, y]);

  useEffect(() => {
    const outside = (e: MouseEvent) => !ref.current?.contains(e.target as Node) && onClose();
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape" || e.key === "Tab") close();
      if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
      e.preventDefault();
      const buttons = Array.from(ref.current?.querySelectorAll<HTMLButtonElement>("button") ?? []);
      const i = buttons.indexOf(document.activeElement as HTMLButtonElement);
      buttons[(i + (e.key === "ArrowDown" ? 1 : buttons.length - 1)) % buttons.length]?.focus();
    };
    document.addEventListener("mousedown", outside);
    document.addEventListener("keydown", key);
    window.addEventListener("blur", onClose);
    return () => {
      document.removeEventListener("mousedown", outside);
      document.removeEventListener("keydown", key);
      window.removeEventListener("blur", onClose);
    };
  }, [onClose]);

  return (
    <div className="menu" role="menu" ref={ref} style={pos}>
      {items.map((item) => (
        <button
          key={item.label}
          role="menuitem"
          aria-disabled={item.disabled || undefined}
          title={item.disabled ? item.hint : undefined}
          onClick={() => {
            if (item.disabled) return;
            close();
            item.onSelect();
          }}
        >
          {item.icon}
          {item.label}
        </button>
      ))}
    </div>
  );
}
