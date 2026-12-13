// Custom firmware: shown instead of the editor while a pedal running the Open Stomp firmware is
// connected. Five pages (six from build 77: its effect modules; build 92: and the Mixer): the sound (preset, chain, block controls), the NAM / IR slots, the pedal's settings,
// its screen (mirrored live, with the remote and screenshots), and its status with diagnostics. The preset list beside it is FwPresets.

import { ArrowClockwiseIcon } from "@phosphor-icons/react";
import { fwJob, setFwUi, useFw, useFwUi, type FwTab } from "../fw";
import FwEffects from "./FwEffects";
import FwMixer from "./FwMixer";
import FwModels, { FwActivity } from "./FwModels";
import { RestartBanner } from "./FwData";
import { FwPresetDialog, FwPresetImport } from "./FwPresets";
import FwSettings from "./FwSettings";
import FwSound, { StickySave } from "./FwSound";
import FwScreen from "./FwScreen";
import FwStatusPage from "./FwStatusPage";
import "./Models.css";
import "./CustomFirmware.css";

const TABS: { tab: FwTab; label: string }[] = [
  { tab: "sound", label: "Sound" },
  { tab: "mixer", label: "Mixer" },
  { tab: "models", label: "Models & IRs" },
  { tab: "modules", label: "Modules" },
  { tab: "settings", label: "Pedal Settings" },
  { tab: "screen", label: "Screen" },
  { tab: "status", label: "Status & Backup" },
];

export default function CustomFirmware() {
  const tab = useFwUi((s) => s.tab);
  const busy = useFw((s) => s.busy != null);
  // build 77: the Modules page only when the pedal has effect modules (or while it's open)
  const effects = useFw((s) => s.modules != null);
  // build 92: the Mixer only when the pedal has its levels
  const mixer = useFw((s) => "mix_gtr" in s.settings);
  const tabs = TABS.filter((t) => (t.tab !== "modules" || effects || tab === "modules") && (t.tab !== "mixer" || mixer || tab === "mixer"));
  return (
    <div className="fw">
      <header className="fw-tabs-bar">
        <nav className="fw-tabs" aria-label="Pedal">
          {tabs.map((t) => (
            <button
              key={t.tab}
              className={`fw-tab ${t.tab === "status" ? "fw-tab-aside" : ""}`}
              aria-current={tab === t.tab ? "page" : undefined}
              title={t.tab === "status" ? "Back up and restore the pedal's data; its raw status, timings and console" : undefined}
              onClick={() => setFwUi({ tab: t.tab })}
            >
              {t.label}
            </button>
          ))}
        </nav>
        <StickySave />
        <button className="button button-small button-quiet" disabled={busy} title="Read the slots, presets and settings from the pedal again" onClick={() => fwJob({ type: "refresh" })}>
          <ArrowClockwiseIcon size={14} /> Refresh
        </button>
      </header>
      <RestartBanner />
      <FwActivity />
      {tab === "sound" ? <FwSound /> : tab === "mixer" ? <FwMixer /> : tab === "models" ? <FwModels /> : tab === "modules" ? <FwEffects /> : tab === "settings" ? <FwSettings /> : tab === "screen" ? <FwScreen /> : <FwStatusPage />}
      <FwPresetDialog />
      <FwPresetImport />
    </div>
  );
}
