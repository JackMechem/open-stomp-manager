import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { ArrowClockwiseIcon, ArrowCircleUpIcon, WarningIcon, BluetoothIcon, CassetteTapeIcon, FlowArrowIcon, GearSixIcon, ListIcon, PlugsConnectedIcon, PlugsIcon, SpeakerHighIcon, StopIcon, GaugeIcon, StackIcon, UsbIcon } from "@phosphor-icons/react";
import { fwJob, num, useFw, useFwStatus, useFwUi } from "../fw";
import { downloadRelease, firmwareAhead, isNewer, releaseName, useRelease } from "../fwRelease";
import { usePrefs } from "../prefs";
import { openInstall, useInstall } from "../install";
import { usePassthrough } from "../passthrough";
import { send, useEditable, useStore } from "../store";
import type { Conn } from "../types";
import { reconnect, release, useReleasing } from "../released";
import { openDialog, openSettings, setPresetsOut, useUi, type Tool } from "../ui";
import { closeBuilder, openBuilder, useBuilder } from "../builder/store";
import { showTool } from "./Tools";
import { FwMixerButton, FwNav, goToPage } from "./CustomFirmware";
import { SideButton } from "./SidePanel";
import { useLegacyLayout, useOnPage } from "./SideContent";
import { FwTunerButton } from "./FwTuner";
import { FwDrumsButton } from "./FwDrums";
import { FwDspButton } from "./FwDsp";
import FwStorageButton from "./FwStorageButton";
import { FwLooperButton } from "./FwLooper";
import DrumIcon from "./DrumIcon";
import "./TopBar.css";

function statusText(c: Conn): { tone: "good" | "busy" | "off"; text: string } {
  const s = c.status;
  if (s.kind === "replaying") return { tone: "busy", text: `Replaying ${Math.round(s.progress * 100)}%` };
  if (s.kind === "disconnected") return { tone: "off", text: "No Pedal" };
  if (c.sync.total > 0 && c.sync.done < c.sync.total) {
    return { tone: "busy", text: `Reading Pedal ${Math.round((c.sync.done / c.sync.total) * 100)}%` };
  }
  if (!s.output || c.listenOnly) return { tone: "busy", text: "Listen Only" };
  return { tone: "good", text: "Connected" };
}

function Status() {
  const conn = useStore((s) => s.sections.conn);
  const released = useFw((f) => f.released);
  if (!conn) return null;
  const { tone, text } = released && conn.status.kind === "disconnected" ? { tone: "off", text: "Disconnected" } : statusText(conn);
  const s = conn.status;
  const via = s.kind === "connected" ? (s.bluetooth ? "Bluetooth" : "USB") : null;
  return (
    <div className="status-group">
      <button
        className={`status status-${tone}`}
        onClick={() => openSettings("pedal")}
        title={s.kind === "connected" ? `${s.port}: connection settings` : "Connection settings"}
      >
        <span className="status-light" />
        {s.kind === "connected" && <span className="status-model" title="Every SORAN model reports the same name on the stock firmware">SORAN pedal</span>}
        {text}
        {via && (
          <span className="status-via">
            {s.kind === "connected" && s.bluetooth ? <BluetoothIcon size={14} /> : <UsbIcon size={14} />}
            {via}
          </span>
        )}
      </button>
      {s.kind === "replaying" && (
        <button className="icon-button" title="Stop the replay" aria-label="Stop the replay" onClick={() => send({ type: "stopReplay" })}>
          <StopIcon size={15} weight="fill" />
        </button>
      )}
    </div>
  );
}

/** The pedal model from the custom firmware's `version` reply ("0.9.0 build 67 model=1"): the unit config's
 *  "BOOT JME=n", 1 the full Dual Stomp, 2 the Dual Stomp Lite, 3 the Tiny Stomp. */
const FW_MODELS: Record<string, string> = { "1": "Dual Stomp", "2": "Dual Stomp Lite", "3": "Tiny Stomp" };

export function fwModel(version: string | null): string | null {
  const m = version?.match(/model=(\d+)/);
  return m ? (FW_MODELS[m[1]] ?? null) : null;
}

/** The pedal's Warning: after (`ovl_warn_t`, build 101), in ms; older builds: 2 s. */
const WARN_AFTER_MS = [1000, 2000, 3000, 5000, 10000];

/** Firmware issue #49: near the DSP's limit, as the pedal's DSP limit warning says it: the peak load (`max=`) above
 * 92% for `afterMs` (the pedal's Warning: after, 2 s before build 101); over once it falls below 85%. A little more
 * and the pedal drops out. */
function useNearLimit(max: number | null, afterMs: number): boolean {
  const since = useRef<number | null>(null);
  const near = useRef(false);
  if (max == null || max < 85) { since.current = null; near.current = false; }
  else if (max > 92) {
    since.current ??= Date.now();
    if (Date.now() - since.current >= afterMs) near.current = true;
  } else if (!near.current) since.current = null;
  return near.current;
}

/** The custom firmware's link: connected, battery and DSP load (custom firmware only). */
function FwStatusPill() {
  const port = useFw((s) => s.port);
  const version = useFw((s) => s.version);
  const model = fwModel(version);
  const ble = useFw((s) => s.transport === "bluetooth");
  const f = useFwStatus();
  const bat = f.bat;
  const pct = bat != null && bat !== "?" ? Number(bat) : null;
  const charging = f.charging === "1";
  const dsp = num(f, "dsp");
  const legacy = useLegacyLayout();
  const warn = useFw((s) => s.settings.ovl_warn);
  const warnT = useFw((s) => s.settings.ovl_warn_t);
  const nearLimit = useNearLimit(num(f, "max"), WARN_AFTER_MS[warnT ?? 1] ?? 2000);
  const near = warn !== 0 && nearLimit;   // (DSP limit warning off on the pedal: none here either)
  // a newer Open Stomp release than the pedal runs: downloaded into the Firmware folder (never installed: that's the
  // Install page's, with the pedal in update mode), and said by the version. A newer beta only on the Beta update
  // channel, and only downloaded from the Install page.
  const release = useRelease((s) => s.release);
  const beta = useRelease((s) => s.beta);
  const downloaded = useRelease((s) => s.downloaded);
  const onBeta = usePrefs((p) => p.updateChannel === "beta");
  const newer =
    release != null && version != null && isNewer(release, version)
      ? release
      : onBeta && beta != null && version != null && isNewer(beta, version)
        ? beta
        : null;
  useEffect(() => {
    if (newer?.supported && !newer.beta) void downloadRelease();
  }, [newer]);
  // firmware newer than this Manager supports: some of it may not show or work here
  // the Status & Backup page is reached from here: this shows it's the page open
  const statusTab = useFwUi((u) => u.tab === "status");
  const installing = useInstall((i) => i.open);
  const statusOpen = statusTab && !installing;
  const ahead = firmwareAhead(version, [release, beta]);
  const label = newer && `${releaseName(newer)}${newer.beta ? " (beta)" : ""}`;
  return (
    <div className="status-group">
      {dsp != null && !legacy && <FwDspButton near={near} />}
      {!legacy && <FwStorageButton />}
      {dsp != null && legacy && (
        <span
          className={`fw-topbar-stat ${dsp >= 90 || near ? "fw-topbar-warn" : ""}`}
          title={near
            ? "Near the DSP's limit: the preset's peak load stays above 92%. A little more and the pedal drops out: try the Amp's Fitted Filter, a shorter Cab or fewer blocks."
            : "DSP load: how much of the pedal's processing the preset uses"}
          aria-label={`DSP load ${Math.round(dsp)}%${near ? ", near the limit" : ""}`}
        >
          DSP <b className="fw-topbar-value">{Math.round(dsp)}%</b>
        </span>
      )}
      {bat != null && (
        <span className={`fw-topbar-stat ${pct != null && pct <= 10 && !charging ? "fw-topbar-warn" : ""}`} title={charging ? "Charging" : f.paused === "1" ? "Charging paused (computer)" : "Battery"}
          aria-label={`${charging ? "Charging" : "Battery"} ${pct == null ? "" : `${pct}%`}`.trim()}
        >
          {charging ? "Charging" : "Battery"} <b className="fw-topbar-value">{pct == null ? "…" : `${pct}%`}</b>
        </span>
      )}
      <button
        className="status status-good"
        aria-current={statusOpen ? "page" : undefined}
        aria-label={`Status & Backup: ${model ?? "pedal"}, Open Stomp ${version ? version.split(" model=")[0] : ""}, ${ble ? "Bluetooth" : "USB"}`}
        onClick={() => goToPage("status")}
        title={`${port ?? ""}: ${model ?? "the pedal"} with the Open Stomp firmware${version ? ` ${version.split(" model=")[0]}` : ""}. Click for its status and backups`}
      >
        <span className="status-light" />
        {model && <span className="status-model">{model}</span>}
        <span className="status-firmware">
          Open Stomp
          {version && (
            <span className="status-version">
              {version.split(" model=")[0]}
              {newer && <span className="status-version-new"> · {newer.supported ? `${label} available` : `${label} needs a newer Manager`}</span>}
              {ahead && <span className="status-version-ahead"> · newer than this Manager</span>}
            </span>
          )}
        </span>
        <span className="status-via">
          {ble ? <BluetoothIcon size={14} /> : <UsbIcon size={14} />}
          {ble ? "Bluetooth" : "USB"}
        </span>
      </button>
      {newer?.supported && (
        <button
          className="icon-button fw-update-button"
          title={`Open Stomp ${label} is out${downloaded && !newer.beta ? " (downloaded to the Firmware folder)" : ""}: install it from the Install page`}
          aria-label={`Install Open Stomp ${newer.version}`}
          onClick={() => openInstall()}
        >
          <ArrowCircleUpIcon size={19} weight="fill" />
        </button>
      )}
      {ahead && (
        <button
          className="icon-button fw-ahead-button"
          title="The pedal's firmware is newer than this Manager knows: some features may not show or work. Update the Manager (App Settings › About)."
          aria-label="Update the Manager"
          onClick={() => {
            send({ type: "checkUpdates" });
            openSettings("about");
          }}
        >
          <WarningIcon size={19} weight="fill" />
        </button>
      )}
    </div>
  );
}

/** Reads everything from a pedal on Open Stomp again. */
function FwRefresh() {
  const busy = useFw((s) => s.busy != null);
  return (
    <button className="icon-button" disabled={busy} title="Read the slots, presets and settings from the pedal again" aria-label="Read the Pedal Again" onClick={() => fwJob({ type: "refresh" })}>
      <ArrowClockwiseIcon size={18} />
    </button>
  );
}

/** Let go of the pedal without closing the Manager; then Connect, in the same place. */
function LetGo() {
  const connected = useFw((s) => s.connected);
  const stock = useStore((s) => s.sections.conn?.status.kind === "connected");
  const released = useFw((s) => s.released);
  const releasing = useReleasing();
  if (released)
    return (
      <button className="button button-small" title="Look for the pedal again" onClick={reconnect}>
        <PlugsConnectedIcon size={15} /> Connect
      </button>
    );
  if (!connected && !stock) return null;
  return (
    <button
      className="icon-button"
      disabled={releasing}
      title={releasing ? "Disconnecting when the pedal is done with what it's doing…" : "Disconnect: let go of the pedal, so other programs can use it"}
      aria-label="Disconnect the Pedal"
      onClick={release}
    >
      <PlugsIcon size={18} />
    </button>
  );
}

/** Opens the tuner, looper or drum machine; its light is on while that tool is running on the pedal. */
function Tools() {
  const extras = useStore((s) => s.sections.extras);
  const editable = useEditable();
  const open = useUi((s) => s.tool);
  const tools: { tool: Tool; label: string; Icon: React.ComponentType<{ size?: number }>; on: boolean }[] = [
    { tool: "tuner", label: "Tuner", Icon: GaugeIcon, on: extras?.tuner.active ?? false },
    { tool: "looper", label: "Looper", Icon: CassetteTapeIcon, on: (extras?.looper.state ?? 0) !== 0 && extras?.looper.state !== 4 },
    { tool: "drums", label: "Drums", Icon: DrumIcon, on: extras?.drum.playing ?? false },
  ];
  return (
    <div className="tools">
      {tools.map(({ tool, label, Icon, on }) => (
        <button key={tool} className={`tool-button ${on ? "tool-button-on" : ""}`} aria-pressed={open === tool} title={label} onClick={() => showTool(tool, editable)}>
          <Icon size={17} />
          {label}
          {on && <span className="tool-button-light" aria-label="running" />}
        </button>
      ))}
    </div>
  );
}

/** Shown while Passthrough plays the pedal on another output (Settings > Audio), on either firmware. */
function PassthroughButton() {
  const pass = usePassthrough((s) => s.pass);
  if (!pass.running) return null;
  return (
    <button className="tool-button tool-button-on" title={`Passthrough: playing ${pass.input} on ${pass.output}`} onClick={() => openSettings("audio")}>
      <SpeakerHighIcon size={17} />
      Passthrough
      <span className="tool-button-light" aria-label="on" />
    </button>
  );
}

/** How tight the top bar is: 0 every name shown, 1 how the pedal is connected as an icon, 2 the tools as icons too, 3 no
 * firmware version (the legacy layout: from 1 the pages as icons). Measured, not taken from the window's width: what sits in the bar (the pedal's name, the Mixer) and the side panel's width change
 * how much room there is. */
function useFit(legacy: boolean) {
  const bar = useRef<HTMLElement>(null);
  const [fit, setFit] = useState(0);
  // the bar's width when each level stopped fitting: a level comes back only once the bar is wider than that
  const tight = useRef<number[]>([]);
  const check = useRef(() => {});
  check.current = () => {
    const el = bar.current;
    if (!el) return;
    const w = el.clientWidth;
    // (the legacy layout's pages are cut off rather than drawn over the tools)
    const nav = el.querySelector<HTMLElement>(".fw-nav");
    const over = el.scrollWidth > w + 1 || (nav != null && nav.scrollWidth > nav.clientWidth + 1);
    if (over && fit < 3) {
      tight.current[fit] = w;
      setFit(fit + 1);
    } else if (!over && fit > 0 && w > (tight.current[fit - 1] ?? 0) + 8) {
      setFit(fit - 1);
    }
  };
  useLayoutEffect(() => {
    const el = bar.current;
    if (!el) return;
    const run = () => check.current();
    const size = new ResizeObserver(run);
    size.observe(el);
    // what's in the bar changing (the connection's text, the Mixer button coming) counts too
    const content = new MutationObserver(run);
    content.observe(el, { subtree: true, childList: true, characterData: true });
    return () => {
      size.disconnect();
      content.disconnect();
    };
  }, []);
  // the other layout: from the start, as what sits in the bar is different
  useLayoutEffect(() => {
    tight.current = [];
    setFit(0);
  }, [legacy]);
  // after each step, look again: one step may not be enough, or the next may fit again
  useLayoutEffect(() => check.current(), [fit]);
  return { bar, fit };
}

export default function TopBar() {
  const modelsOpen = useUi((s) => s.dialog?.kind === "models");
  const building = useBuilder((s) => s.open);
  const fw = useFw((s) => s.connected);
  const presetsOut = useUi((s) => s.presetsOut);
  // (else the side panel has them: SidePanel.tsx)
  const onPage = useOnPage();
  const legacy = useLegacyLayout();
  const { bar, fit } = useFit(legacy);
  return (
    <header ref={bar} className={`topbar ${fit ? `topbar-fit-${fit}` : ""}`}>
      {/* a phone only (styles/phone.css) */}
      <button className="presets-button" aria-expanded={presetsOut} onClick={() => setPresetsOut(!presetsOut)}>
        <ListIcon size={20} />
        Presets
      </button>
      <SideButton />
      {fw && legacy && <FwNav />}
      <div className="topbar-end">
        {!fw && (
          <>
            <Tools />
            <button className="tool-button" aria-pressed={modelsOpen} title="Models & IRs (Ctrl+M)" onClick={() => openDialog({ kind: "models" })}>
              <StackIcon size={17} />
              Models & IRs
            </button>
            <button className="tool-button builder-button" aria-pressed={building} title="Draw your own effect for a pedal on Open Stomp" onClick={building ? closeBuilder : openBuilder}>
              <FlowArrowIcon size={17} />
              Effect Builder
            </button>
            <span className="topbar-divider" />
          </>
        )}
        {fw && onPage && (
          <>
            <FwTunerButton />
            <FwLooperButton />
            <FwDrumsButton />
            <FwMixerButton />
            <span className="topbar-divider" />
          </>
        )}
        <PassthroughButton />
        {fw ? <FwStatusPill /> : <Status />}
        {fw && <FwRefresh />}
        <LetGo />
        <button className="icon-button" title="App Settings (Ctrl+,)" aria-label="App Settings" onClick={() => openSettings()}>
          <GearSixIcon size={19} />
        </button>
      </div>
    </header>
  );
}
