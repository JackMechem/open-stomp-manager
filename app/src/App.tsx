import { useEffect, useRef } from "react";
import CustomFirmware from "./components/CustomFirmware";
import FwPresets from "./components/FwPresets";
import Dialogs from "./components/Dialogs";
import Editor from "./components/Editor";
import Install from "./components/Install";
import LogPanel from "./components/LogPanel";
import PresetList from "./components/PresetList";
import ToolPopup from "./components/Tools";
import Announcer from "./components/Announcer";
import ConfirmHost from "./components/Confirm";
import TopBar from "./components/TopBar";
import UpdateBanner from "./components/UpdateBanner";
import UsbAccess from "./components/UsbAccess";
import { focusLost, focusPage } from "./focus";
import { setFwUi, useFw } from "./fw";
import { useInstall } from "./install";
import { useStore } from "./store";
import { openDialog, openSettings, setShowLog, useUi } from "./ui";
import "./styles/layout.css";

/** `STOMP_DEV=log,import,import-ir,save,rename,settings` opens those at startup (for screenshots). */
function useDevFlags() {
  const flags = useStore((s) => s.sections.catalog?.devFlags);
  useEffect(() => {
    if (!flags) return;
    const has = (f: string) => flags.includes(f);
    if (has("log")) setShowLog(true);
    if (has("import")) openDialog({ kind: "import", slotKind: "amp", slot: null });
    if (has("import-ir")) openDialog({ kind: "import", slotKind: "ir", slot: null });
    if (has("save")) openDialog({ kind: "save", slot: 0, name: "Big Muff Lead" });
    if (has("rename")) openDialog({ kind: "rename", slotKind: "amp", slot: 0, name: "SVT G10 .5" });
    if (has("settings")) openSettings();
  }, [flags]);
}

export default function App() {
  const showLog = useUi((s) => s.showLog);
  const customFirmware = useFw((s) => s.connected);
  // a pedal with Open Stomp was found on USB but the computer refused to open it (Linux: no udev rule yet)
  const usbDenied = useFw((s) => s.usbDenied && !s.connected);
  // ... or another program, most likely another Manager window, has it open (issue #52)
  const usbBusy = useFw((s) => s.usbBusy && !s.connected);
  // Install firmware: shown over either kind of pedal, and kept while the pedal is in update mode (neither)
  const installing = useInstall((s) => s.open);
  useDevFlags();

  // the log opened by its shortcut takes the focus; when it closes with the focus in it, that goes back
  const logFrom = useRef<HTMLElement | null>(null);
  const logShown = useRef(showLog);
  useEffect(() => {
    if (logShown.current === showLog) return;
    logShown.current = showLog;
    if (showLog && logFrom.current) document.querySelector<HTMLElement>(".log")?.focus();
    if (showLog) return;
    if (focusLost()) logFrom.current?.isConnected ? logFrom.current.focus() : focusPage();
    logFrom.current = null;
  }, [showLog]);

  // Ctrl+L (⌘L) shows or hides the activity log, Ctrl+, opens Settings, Ctrl+M the models
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
      const key = e.key.toLowerCase();
      if (key === "l") {
        // (not out of an open dialog)
        if (!showLog && !document.querySelector(".modal")) logFrom.current = document.activeElement as HTMLElement | null;
        setShowLog(!showLog);
      }
      else if (key === ",") openSettings();
      else if (key === "m") customFirmware ? setFwUi({ tab: "models" }) : openDialog({ kind: "models" });
      else return;
      e.preventDefault();
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [showLog, customFirmware]);

  // while Install Firmware is open the presets can't be used (it may be about to flash the pedal): out of reach
  useEffect(() => {
    const list = document.querySelector(".presets");
    list?.toggleAttribute("inert", installing);
    return () => list?.removeAttribute("inert");
  }, [installing, customFirmware]);

  return (
    <div className={`app ${showLog ? "app-log" : ""} ${customFirmware ? "app-fw" : ""} ${installing ? "app-installing" : ""}`}>
      <TopBar />
      {customFirmware ? <FwPresets /> : <PresetList />}
      <main className="main">
        <UpdateBanner />
        {usbDenied && !installing && <UsbAccess what="the pedal's USB connection" />}
        {usbBusy && !installing && (
          <div className="usb-access">
            <strong>Another program has the pedal open</strong>
            <p>Probably another Open Stomp Manager window: close it, and this one connects to the pedal by itself.</p>
          </div>
        )}
        {installing ? <Install /> : customFirmware ? <CustomFirmware /> : <Editor />}
      </main>
      {showLog && <LogPanel />}
      <Dialogs />
      <ToolPopup />
      <ConfirmHost />
      <Announcer />
    </div>
  );
}
