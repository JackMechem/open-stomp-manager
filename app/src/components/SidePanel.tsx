// The side panel: the name, a pedal on Open Stomp's pages and tools as a strip of icons, and the presets, or what the page shown puts
// there instead (SideContent.tsx). It can be made wider or narrower at its edge
// and collapsed: then the menu button at the start of the top bar shows it over the page while the pointer is on it, and a click
// keeps it open again. The Effect Builder always has it collapsed. On a phone (styles/phone.css) its parts are a bar at the
// bottom and a drawer instead.

import { useEffect, useRef, useState } from "react";
import { flushSync } from "react-dom";
import { CaretDoubleLeftIcon, CaretDoubleRightIcon, ListIcon } from "@phosphor-icons/react";
import { useBuilder } from "../builder/store";
import { focusLost, switchSide } from "../focus";
import { useFw } from "../fw";
import { useStore } from "../store";
import { isPhone, setSideCollapsed, setSidePeek, setSideSlot, setSideWidth, SIDE_MAX, SIDE_MIN, SIDE_MIN_FW, useUi } from "../ui";
import { FwMixerButton, FwNav, goToPage } from "./CustomFirmware";
import { FwDrumsButton } from "./FwDrums";
import { FwLooperButton } from "./FwLooper";
import FwPresets from "./FwPresets";
import { FwTunerButton } from "./FwTuner";
import PresetList from "./PresetList";
import { useLegacyLayout, usePhone } from "./SideContent";
import "./SidePanel.css";

/** How long the pointer may be off the panel before it goes away: the way from the button to it, or a slip at its edge. */
const LEAVE_MS = 280;
let leaving: ReturnType<typeof setTimeout> | undefined;
const stay = () => clearTimeout(leaving);
function leave() {
  stay();
  leaving = setTimeout(() => {
    // (not from under a preset's menu, a drag, or a search being typed)
    const busy = document.querySelector(".side .menu, .side-resizing, .preset-items-dragging") || document.activeElement?.matches(".side input");
    if (busy) leave();
    else setSidePeek(false);
  }, LEAVE_MS);
}

/** Collapsed by the user, or by the Effect Builder, which needs the room. */
export function useSideCollapsed() {
  const building = useBuilder((s) => s.open);
  const legacy = useLegacyLayout();
  return (useUi((s) => s.sideCollapsed) && !legacy) || building;
}

/** The browser build (web/) only: which Manager the page is, under the name (without the git hash). */
function WebVersion() {
  const version = useStore((s) => s.sections.catalog?.appVersion);
  return version ? <span className="brand-version">{version.split(" ")[0]}</span> : null;
}

function Brand() {
  return (
    <>
      <span className="brand-mark" aria-hidden />
      <span className="brand-name">
        Open Stomp
        {import.meta.env.VITE_WEB && <WebVersion />}
      </span>
    </>
  );
}

/** Collapsed: the menu button and the name, first in the top bar. The legacy layout: always the name. */
export function SideButton() {
  const collapsed = useSideCollapsed();
  const building = useBuilder((s) => s.open);
  const peek = useUi((s) => s.sidePeek);
  if (useLegacyLayout())
    return (
      <div className="side-start">
        <Brand />
      </div>
    );
  if (!collapsed) return null;
  const Icon = peek && !building ? CaretDoubleRightIcon : ListIcon;
  return (
    <div className="side-start">
      <button
        className="icon-button side-button"
        aria-label={building ? "Side Panel" : "Keep the Side Panel Open"}
        aria-expanded={peek}
        title={building ? undefined : "Keep the side panel open (Ctrl+\\)"}
        onPointerEnter={(e) => {
          if (e.pointerType !== "mouse") return;
          stay();
          setSidePeek(true);
        }}
        onPointerLeave={(e) => e.pointerType === "mouse" && leave()}
        onClick={(e) => {
          if (!building) return setSideCollapsed(false);
          flushSync(() => setSidePeek(true));
          // (from the keyboard: into the panel, as it goes away when the focus is elsewhere)
          if (e.detail === 0) document.querySelector<HTMLElement>(".side .fw-nav-item, .side input")?.focus();
        }}
      >
        <Icon size={19} />
      </button>
      <Brand />
    </div>
  );
}

/** The panel's edge: drag it, or use the arrow keys; a double click goes back to the usual width. */
function Resizer({ panel, min }: { panel: React.RefObject<HTMLDivElement | null>; min: number }) {
  const width = useUi((s) => s.sideWidth);
  const [now, setNow] = useState(0);
  const from = useRef<{ x: number; width: number } | null>(null);
  const measured = () => Math.round(panel.current?.getBoundingClientRect().width ?? 0);
  useEffect(() => setNow(measured()), [width, min]);
  const end = () => {
    from.current = null;
    document.documentElement.classList.remove("side-resizing");
  };
  useEffect(() => end, []);
  return (
    <div
      className="side-edge"
      role="separator"
      aria-orientation="vertical"
      aria-label="Side panel width"
      aria-valuemin={min}
      aria-valuemax={SIDE_MAX}
      aria-valuenow={now}
      aria-valuetext={`${now} pixels`}
      tabIndex={0}
      title="Drag to resize, double-click for the usual width"
      onPointerDown={(e) => {
        if (e.button !== 0) return;
        e.preventDefault();
        e.currentTarget.setPointerCapture(e.pointerId);
        from.current = { x: e.clientX, width: measured() };
        document.documentElement.classList.add("side-resizing");
      }}
      onPointerMove={(e) => from.current && setSideWidth(from.current.width + e.clientX - from.current.x, min)}
      onPointerUp={end}
      onPointerCancel={end}
      onLostPointerCapture={end}
      onDoubleClick={() => setSideWidth(null)}
      onKeyDown={(e) => {
        const step = e.key === "ArrowLeft" ? -16 : e.key === "ArrowRight" ? 16 : 0;
        if (!step) return;
        e.preventDefault();
        setSideWidth(measured() + step, min);
      }}
    />
  );
}

export default function SidePanel() {
  const fw = useFw((s) => s.connected);
  const collapsed = useSideCollapsed();
  const building = useBuilder((s) => s.open);
  const peek = useUi((s) => s.sidePeek);
  // the page's own part is there, not the presets
  const filled = useUi((s) => s.sideFilled);
  const panel = useRef<HTMLDivElement>(null);
  const phone = usePhone();
  const legacy = useLegacyLayout();

  // F6 goes between the side and the page, in any layout (a phone: its pages and presets are elsewhere)
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "F6" || e.ctrlKey || e.metaKey || e.altKey || isPhone() || document.querySelector(".modal")) return;
      e.preventDefault();
      if (collapsed && !panel.current?.contains(document.activeElement)) flushSync(() => setSidePeek(true));
      switchSide();
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [collapsed]);

  // Ctrl+\ collapses and expands it; Ctrl+F goes to the page's search, else to the presets' (their own shortcut), which must
  // be in reach first
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || e.altKey || isPhone() || legacy || document.querySelector(".modal")) return;
      if (e.key === "\\" && !building) {
        e.preventDefault();
        setSideCollapsed(!collapsed);
      } else if (e.key.toLowerCase() === "f") {
        const search = panel.current?.querySelector<HTMLInputElement>(".side-page input");
        flushSync(() => {
          if (collapsed) setSidePeek(true);
          if (filled && !search) goToPage("sound");
        });
        if (!search) return;
        e.preventDefault();
        search.focus();
        search.select();
      }
    };
    document.addEventListener("keydown", onKey, true);
    return () => document.removeEventListener("keydown", onKey, true);
  }, [collapsed, building, filled, legacy]);

  // shown over the page: Escape, a press or the focus going elsewhere puts it away
  useEffect(() => {
    if (!peek) return;
    const inside = (t: EventTarget | null) => t instanceof Element && t.closest(".side, .side-button, .menu, .overlay") != null;
    const onDown = (e: PointerEvent) => !inside(e.target) && setSidePeek(false);
    const onFocus = (e: FocusEvent) => !inside(e.target) && setSidePeek(false);
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || document.querySelector(".menu, .modal")) return;
      // (a search is cleared first)
      if (e.target instanceof HTMLInputElement && e.target.value) return;
      if (panel.current?.contains(document.activeElement)) document.querySelector<HTMLElement>(".side-button")?.focus();
      setSidePeek(false);
    };
    document.addEventListener("pointerdown", onDown);
    document.addEventListener("focusin", onFocus);
    document.addEventListener("keydown", onKey, true);
    return () => {
      document.removeEventListener("pointerdown", onDown);
      document.removeEventListener("focusin", onFocus);
      document.removeEventListener("keydown", onKey, true);
    };
  }, [peek]);

  // the button that was pressed is gone (or out of reach): the focus goes to the one that undoes it
  const was = useRef(collapsed);
  useEffect(() => {
    if (was.current === collapsed) return;
    was.current = collapsed;
    if (focusLost() || (collapsed && panel.current?.contains(document.activeElement)))
      document.querySelector<HTMLElement>(collapsed ? ".side-button" : ".side-collapse")?.focus({ preventScroll: true });
  }, [collapsed]);

  // the legacy layout: the presets alone (the Effect Builder: nothing)
  if (legacy) return building ? null : <div className="side">{fw ? <FwPresets /> : <PresetList />}</div>;

  return (
    <div
      ref={panel}
      className="side"
      role="region"
      aria-label="Side panel"
      onPointerEnter={stay}
      onPointerLeave={(e) => e.pointerType === "mouse" && peek && leave()}
    >
      <div className="side-head">
        <Brand />
        {!building && (
          <button
            className="icon-button side-collapse"
            title={collapsed ? "Keep the side panel open (Ctrl+\\)" : "Collapse the side panel (Ctrl+\\)"}
            aria-label={collapsed ? "Keep the Side Panel Open" : "Collapse the Side Panel"}
            onClick={() => setSideCollapsed(!collapsed)}
          >
            {collapsed ? <CaretDoubleRightIcon size={17} /> : <CaretDoubleLeftIcon size={17} />}
          </button>
        )}
      </div>
      {fw && (
        <div className="side-strip">
          <FwNav />
          {!phone && (
            <div className="side-tools" role="group" aria-label="Tools">
              <FwTunerButton />
              <FwLooperButton />
              <FwDrumsButton />
              <FwMixerButton />
            </div>
          )}
        </div>
      )}
      <div className="side-content">
        <div className="side-slot" ref={setSideSlot} hidden={!filled} />
        {fw ? <FwPresets hidden={filled} /> : <PresetList />}
      </div>
      <Resizer panel={panel} min={fw ? SIDE_MIN_FW : SIDE_MIN} />
    </div>
  );
}
