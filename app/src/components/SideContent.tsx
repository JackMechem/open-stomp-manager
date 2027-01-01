// What a page puts in the side panel (SidePanel.tsx) in place of the presets: its views and categories. It is drawn by
// the page, so it keeps the page's own state. A phone has no side panel: pages show the same things on the page there.

import { useLayoutEffect, useSyncExternalStore } from "react";
import { createPortal } from "react-dom";
import { CheckIcon, MagnifyingGlassIcon, XIcon, type Icon } from "@phosphor-icons/react";
import { PHONE, setSideFilled, useUi } from "../ui";

const phone = window.matchMedia(PHONE);
const onPhone = (l: () => void) => {
  phone.addEventListener("change", l);
  return () => phone.removeEventListener("change", l);
};
/** A small screen, as it changes: the page then shows what would be in the side panel itself. */
export const usePhone = () => useSyncExternalStore(onPhone, () => phone.matches);

/** The layout before the side panel had the pages (App Settings › Appearance). A phone has its own. */
export function useLegacyLayout() {
  const small = usePhone();
  return useUi((s) => s.legacyLayout) && !small;
}
/** Pages show their own searches, views and categories, as the side panel doesn't have them: a phone, or the legacy layout. */
export function useOnPage() {
  const small = usePhone();
  return useUi((s) => s.legacyLayout) || small;
}

export default function SideContent({ title, children }: { title: string; children: React.ReactNode }) {
  const slot = useUi((s) => s.sideSlot);
  const show = !useOnPage() && slot != null;
  useLayoutEffect(() => {
    if (!show) return;
    setSideFilled(true);
    return () => setSideFilled(false);
  }, [show]);
  if (!show) return null;
  return createPortal(
    <aside className="side-page" aria-label={title}>
      <h2 className="presets-title">{title}</h2>
      {children}
    </aside>,
    slot,
  );
}

/** A list's search, on the page above the list. */
export function ListSearch({ value, label, onChange }: { value: string; label: string; onChange: (v: string) => void }) {
  return (
    <label className="fx-search list-search">
      <MagnifyingGlassIcon size={15} aria-hidden />
      <input value={value} placeholder={label} aria-label={label} onChange={(e) => onChange(e.target.value)} onKeyDown={(e) => e.key === "Escape" && onChange("")} />
      {value && (
        <button className="fx-search-clear" aria-label="Clear the search" onClick={() => onChange("")}>
          <XIcon size={13} weight="bold" />
        </button>
      )}
    </label>
  );
}

/** One of a page's tabs (with an icon), or of what is in it (without: a block to filter by, a shell to open). */
export function SideItem({ on, icon: TabIcon, filter, count, dot, module, children, onClick }: {
  on: boolean;
  /** A tab's icon. */
  icon?: Icon;
  /** Narrows the list on the page: chosen, it has a tick, where a tab is filled. */
  filter?: boolean;
  count?: React.ReactNode;
  /** An accent dot after the name: why. */
  dot?: string;
  /** A block's colour before the name (data-module). */
  module?: string;
  children: React.ReactNode;
  onClick: () => void;
}) {
  return (
    <button className={`side-item ${filter ? "side-item-filter" : ""}`} aria-current={(!filter && on) || undefined} aria-pressed={filter ? on : undefined} data-module={module} onClick={onClick}>
      {TabIcon && <TabIcon className="side-icon" size={17} weight={on ? "fill" : "regular"} aria-hidden />}
      {module && <span className="fx-dot" aria-hidden />}
      <span className="side-item-name">{children}</span>
      {filter && on && <CheckIcon className="side-tick" size={13} weight="bold" aria-hidden />}
      {dot && <span className="fx-update-dot" role="img" aria-label={dot} title={dot} />}
      {count != null && <span className="side-item-count">{count}</span>}
    </button>
  );
}
