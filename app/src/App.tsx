import { useEffect } from "react";
import CustomFirmware from "./components/CustomFirmware";
import FwPresets from "./components/FwPresets";
import Dialogs from "./components/Dialogs";
import Editor from "./components/Editor";
import LogPanel from "./components/LogPanel";
import PresetList from "./components/PresetList";
import ToolPopup from "./components/Tools";
import TopBar from "./components/TopBar";
import UpdateBanner from "./components/UpdateBanner";
import { setFwUi, useFw } from "./fw";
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
  useDevFlags();

  // Ctrl+L (⌘L) shows or hides the activity log, Ctrl+, opens Settings, Ctrl+M the models
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
      const key = e.key.toLowerCase();
      if (key === "l") setShowLog(!showLog);
      else if (key === ",") openSettings();
      else if (key === "m") customFirmware ? setFwUi({ tab: "models" }) : openDialog({ kind: "models" });
      else return;
      e.preventDefault();
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [showLog, customFirmware]);

  return (
    <div className={`app ${showLog ? "app-log" : ""} ${customFirmware ? "app-fw" : ""}`}>
      <TopBar />
      {customFirmware ? <FwPresets /> : <PresetList />}
      <main className="main">
        <UpdateBanner />
        {customFirmware ? <CustomFirmware /> : <Editor />}
      </main>
      {showLog && <LogPanel />}
      <Dialogs />
      <ToolPopup />
    </div>
  );
}
