// Custom firmware (private): shown instead of the editor while a pedal running the Open Stomp firmware is
// connected. Four pages: the sound (preset, chain, block controls), the NAM / IR slots, the pedal's settings,
// and its status with diagnostics. The preset list beside it is FwPresets.

import { ArrowClockwiseIcon } from "@phosphor-icons/react";
import { fwJob, setFwUi, useFw, useFwUi, type FwTab } from "../fw";
import FwModels, { FwActivity } from "./FwModels";
import { FwPresetDialog } from "./FwPresets";
import FwSettings from "./FwSettings";
import FwSound from "./FwSound";
import FwStatusPage from "./FwStatusPage";
import "./Models.css";
import "./CustomFirmware.css";

const TABS: { tab: FwTab; label: string }[] = [
  { tab: "sound", label: "Sound" },
  { tab: "models", label: "Models & IRs" },
  { tab: "settings", label: "Pedal Settings" },
  { tab: "status", label: "Status" },
];

export default function CustomFirmware() {
  const tab = useFwUi((s) => s.tab);
  const busy = useFw((s) => s.busy != null);
  return (
    <div className="fw">
      <header className="fw-tabs-bar">
        <nav className="fw-tabs" role="tablist" aria-label="Pedal">
          {TABS.map((t) => (
            <button key={t.tab} role="tab" className="fw-tab" aria-selected={tab === t.tab} onClick={() => setFwUi({ tab: t.tab })}>
              {t.label}
            </button>
          ))}
        </nav>
        <button className="button button-small button-quiet" disabled={busy} title="Read the slots, presets and settings from the pedal again" onClick={() => fwJob({ type: "refresh" })}>
          <ArrowClockwiseIcon size={14} /> Refresh
        </button>
      </header>
      <FwActivity />
      {tab === "sound" ? <FwSound /> : tab === "models" ? <FwModels /> : tab === "settings" ? <FwSettings /> : <FwStatusPage />}
      <FwPresetDialog />
    </div>
  );
}
