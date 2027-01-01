// Custom firmware: shown instead of the editor while a pedal running the Open Stomp firmware is connected. Its pages
// (the sound: preset, chain, block controls; the NAM / IR slots; the effect modules, from build 77; the shells;
// the pedal's settings; its screen, mirrored live; its status and backups) are chosen in the side panel (FwNav); the Mixer (build 92)
// is a popup from there. The preset list beside it is FwPresets.

import { CpuIcon, GearIcon, LayoutIcon, MonitorIcon, StackIcon, WaveformIcon } from "@phosphor-icons/react";
import { getFwUi, setFwUi, useFw, useFwUi, type FwTab } from "../fw";
import { onManage } from "../fwManage";
import { closeBuilder } from "../builder/store";
import { closeInstall, useInstall } from "../install";
import { useKeepFocus } from "../focus";
import { isPhone } from "../ui";
import { DoomRunning } from "./FwDoom";
import FwEffects from "./FwEffects";
import { FwMixerPopup } from "./FwMixer";
import MixerIcon from "./MixerIcon";
import FwModels, { FwActivity, PedalNote } from "./FwModels";
import { RestartBanner } from "./FwData";
import { FwPresetDialog, FwPresetImport } from "./FwPresets";
import { FwTunerPopup } from "./FwTuner";
import { FwDrumsPopup } from "./FwDrums";
import { FwLooperPopup } from "./FwLooper";
import { FwDspPopup } from "./FwDsp";
import { FwStoragePopup } from "./FwStorageButton";
import FwSettings, { STORAGE_PAGE } from "./FwSettings";
import FwShells from "./FwShells";
import FwSound from "./FwSound";
import FwScreen from "./FwScreen";
import FwStatusPage from "./FwStatusPage";
import { useLegacyLayout, usePhone } from "./SideContent";
import "./Models.css";
import "./CustomFirmware.css";

/** The pages, in the side panel. Status & Backup opens from the connection pill beside them. */
const PAGES: { tab: FwTab; label: string; Icon: typeof GearIcon; /** On a phone's narrow bar. */ short?: string }[] = [
  { tab: "sound", label: "Sound", Icon: WaveformIcon },
  { tab: "models", label: "Models & IRs", short: "Models", Icon: StackIcon },
  { tab: "modules", label: "Modules", Icon: CpuIcon },
  { tab: "shells", label: "Shells", Icon: LayoutIcon },
  { tab: "settings", label: "Pedal Settings", short: "Settings", Icon: GearIcon },
  { tab: "screen", label: "Screen", Icon: MonitorIcon },
];

/** Each page's name (Status & Backup's Back says where it goes). */
export const PAGE_NAME: Record<FwTab, string> = {
  ...(Object.fromEntries(PAGES.map((p) => [p.tab, p.label])) as Record<FwTab, string>),
  status: "Status & Backup",
};

/** Go to a page (the Install page, when open, closes first: it covers every page). */
export function goToPage(tab: FwTab) {
  closeInstall();
  closeBuilder();
  const from = getFwUi().tab;
  setFwUi(tab === "status" && from !== "status" ? { tab, back: from } : { tab });
  if (isPhone()) document.querySelector(".main")?.scrollTo(0, 0);
}

onManage(() => {
  setFwUi({ group: STORAGE_PAGE });
  goToPage("settings");
  document.querySelector(".main")?.scrollTo(0, 0);
});

/** The pages of a pedal on Open Stomp: the side panel's strip of icons (a phone: the bar at the bottom; the legacy layout: the top bar). */
export function FwNav() {
  // while the Install page is open no page is the current one
  const installing = useInstall((s) => s.open);
  const tab = useFwUi((s) => (installing ? null : s.tab));
  // build 77: the Modules page only when the pedal has effect modules (or while it's open)
  const effects = useFw((s) => s.modules != null);
  // (and the Shells page with shells)
  const shells = useFw((s) => s.shells != null);
  const phone = usePhone();
  const legacy = useLegacyLayout();
  const pages = PAGES.filter((p) => tab === p.tab || (p.tab === "modules" ? effects : p.tab === "shells" ? shells : true));
  return (
    <nav className="fw-nav" aria-label="Pedal pages">
      {pages.map(({ tab: t, label, short, Icon }) => (
        <button key={t} className="fw-nav-item" aria-current={tab === t ? "page" : undefined} aria-label={label} title={legacy ? label : undefined} onClick={() => goToPage(t)}>
          <Icon size={19} weight={tab === t ? "fill" : "regular"} />
          <span className="fw-nav-label">{phone ? (short ?? label) : label}</span>
        </button>
      ))}
    </nav>
  );
}

/** The Mixer's button for the side panel (a phone: the top bar; build 92: only when the pedal has its levels). */
export function FwMixerButton() {
  const legacy = useLegacyLayout();
  const open = useFwUi((s) => s.mixer);
  const has = useFw((s) => "mix_gtr" in s.settings);
  if (!has) return null;
  return (
    <button className="tool-button" aria-pressed={open} title={legacy ? "The levels of everything the pedal plays" : undefined} onClick={() => setFwUi({ mixer: !open })}>
      <MixerIcon size={17} />
      <span className="tool-label">Mixer</span>
    </button>
  );
}

export default function CustomFirmware() {
  const tab = useFwUi((s) => s.tab);
  const mixer = useFwUi((s) => s.mixer);
  const doom = useFw((s) => s.doom);
  useKeepFocus(useFw((s) => s.busy != null));
  if (doom)
    return (
      <div className="fw">
        <FwActivity />
        <DoomRunning />
      </div>
    );
  return (
    <div className="fw">
      <RestartBanner />
      <FwActivity />
      <PedalNote />
      {tab === "sound" ? <FwSound /> : tab === "models" ? <FwModels /> : tab === "modules" ? <FwEffects /> : tab === "shells" ? <FwShells /> : tab === "settings" ? <FwSettings /> : tab === "screen" ? <FwScreen /> : <FwStatusPage />}
      {mixer && <FwMixerPopup />}
      <FwTunerPopup />
      <FwDrumsPopup />
      <FwLooperPopup />
      <FwDspPopup />
      <FwStoragePopup />
      <FwPresetDialog />
      <FwPresetImport />
    </div>
  );
}
