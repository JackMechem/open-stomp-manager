// Custom firmware: shown instead of the editor while a pedal running the Open Stomp firmware is connected. Its pages
// (the sound: preset, chain, block controls; the NAM / IR slots; the effect modules, from build 77; the shells;
// the pedal's settings; its screen, mirrored live; its status and backups) are chosen in the top bar (FwNav); the Mixer (build 92)
// is a popup from there. The preset list beside it is FwPresets.

import { CpuIcon, FadersHorizontalIcon, GearSixIcon, LayoutIcon, MonitorIcon, SlidersHorizontalIcon, StackIcon, WaveformIcon } from "@phosphor-icons/react";
import { getFwUi, setFwUi, useFw, useFwUi, type FwTab } from "../fw";
import { closeBuilder } from "../builder/store";
import { closeInstall, useInstall } from "../install";
import { useKeepFocus } from "../focus";
import { isPhone } from "../ui";
import { DoomRunning } from "./FwDoom";
import FwEffects from "./FwEffects";
import { FwMixerPopup } from "./FwMixer";
import FwModels, { FwActivity, PedalNote } from "./FwModels";
import { RestartBanner } from "./FwData";
import { FwPresetDialog, FwPresetImport } from "./FwPresets";
import { FwTunerPopup } from "./FwTuner";
import { FwDrumsPopup } from "./FwDrums";
import { FwLooperPopup } from "./FwLooper";
import FwSettings from "./FwSettings";
import FwShells from "./FwShells";
import FwSound from "./FwSound";
import FwScreen from "./FwScreen";
import FwStatusPage from "./FwStatusPage";
import "./Models.css";
import "./CustomFirmware.css";

/** The pages, in the top bar. Status & Backup opens from the connection pill beside them. */
const PAGES: { tab: FwTab; label: string; Icon: typeof GearSixIcon }[] = [
  { tab: "sound", label: "Sound", Icon: WaveformIcon },
  { tab: "models", label: "Models & IRs", Icon: StackIcon },
  { tab: "modules", label: "Modules", Icon: CpuIcon },
  { tab: "shells", label: "Shells", Icon: LayoutIcon },
  { tab: "settings", label: "Pedal Settings", Icon: SlidersHorizontalIcon },
  { tab: "screen", label: "Screen", Icon: MonitorIcon },
];

/** Each page's name (Status & Backup's Back says where it goes). */
export const PAGE_NAME: Record<FwTab, string> = {
  ...(Object.fromEntries(PAGES.map((p) => [p.tab, p.label])) as Record<FwTab, string>),
  status: "Status & Backup",
};

/** The pages of a pedal on Open Stomp, as the top bar's first group. */
/** Go to a page (the Install page, when open, closes first: it covers every page). */
export function goToPage(tab: FwTab) {
  closeInstall();
  closeBuilder();
  const from = getFwUi().tab;
  setFwUi(tab === "status" && from !== "status" ? { tab, back: from } : { tab });
  if (isPhone()) document.querySelector(".main")?.scrollTo(0, 0);
}

export function FwNav() {
  // while the Install page is open no page is the current one
  const installing = useInstall((s) => s.open);
  const tab = useFwUi((s) => (installing ? null : s.tab));
  // build 77: the Modules page only when the pedal has effect modules (or while it's open)
  const effects = useFw((s) => s.modules != null);
  // (and the Shells page with shells)
  const shells = useFw((s) => s.shells != null);
  const pages = PAGES.filter((p) => tab === p.tab || (p.tab === "modules" ? effects : p.tab === "shells" ? shells : true));
  return (
    <nav className="fw-nav" aria-label="Pedal pages">
      {pages.map(({ tab: t, label, Icon }) => (
        <button key={t} className="fw-nav-item" title={label} aria-current={tab === t ? "page" : undefined} onClick={() => goToPage(t)}>
          <Icon size={17} weight={tab === t ? "fill" : "regular"} />
          <span className="fw-nav-label">{label}</span>
        </button>
      ))}
    </nav>
  );
}

/** The Mixer's button for the top bar (build 92: only when the pedal has its levels). */
export function FwMixerButton() {
  const open = useFwUi((s) => s.mixer);
  const has = useFw((s) => "mix_gtr" in s.settings);
  if (!has) return null;
  return (
    <button className="tool-button" aria-pressed={open} title="The levels of everything the pedal plays" onClick={() => setFwUi({ mixer: !open })}>
      <FadersHorizontalIcon size={17} />
      Mixer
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
      <FwPresetDialog />
      <FwPresetImport />
    </div>
  );
}
