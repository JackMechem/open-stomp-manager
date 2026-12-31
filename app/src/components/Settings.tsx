// Settings: the app's look, the pedal's system settings and connection, links to the user guide,
// tools for testing, and the version.

import {
  ArrowSquareOutIcon,
  ArrowsClockwiseIcon,
  ClipboardTextIcon,
  CpuIcon,
  FadersIcon,
  FileCssIcon,
  FloppyDiskIcon,
  InfoIcon,
  PaletteIcon,
  PlugIcon,
  QuestionIcon,
  GearIcon,
  SpeakerHighIcon,
  WrenchIcon,
  XIcon,
} from "@phosphor-icons/react";
import { invoke } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import { useEffect, useId, useState } from "react";
import { reloadCustomCss, setCustomCss, setTheme, setUpdateChannel, STARTER_THEME, THEMES, usePrefs, type ThemeId, type UpdateChannel } from "../prefs";
import { openInstall } from "../install";
import { refreshDevices, setDevice, setVolume, startPassthrough, stopPassthrough, usePassthrough, volumeText, type AudioDevice } from "../passthrough";
import { checkRelease } from "../fwRelease";
import { setFwUi, useFw } from "../fw";
import { reconnect, release, useReleasing } from "../released";
import { goToPage } from "./CustomFirmware";
import { openLink, send, useReadOnlyReason, useStore } from "../store";
import { DOCS } from "../text";
import { askAllAgain, useSkippedCount } from "../dialogs";
import type { UpdateState } from "../types";
import { closeDialog, openDialog, openSettings, setLegacyLayout, setShowLog, useUi, type SettingsSection } from "../ui";
import { CloseButton, Message, Modal } from "./Modal";
import Slider from "./Slider";
import ThemeEditor from "./ThemeEditor";
import { fwModel } from "./TopBar";
import "./Settings.css";
import { usePhone } from "./SideContent";

const SECTIONS: { id: SettingsSection; label: string; Icon: typeof PaletteIcon }[] = [
  { id: "appearance", label: "Appearance", Icon: PaletteIcon },
  { id: "pedal", label: "Pedal", Icon: FadersIcon },
  { id: "audio", label: "Audio", Icon: SpeakerHighIcon },
  { id: "help", label: "Help", Icon: QuestionIcon },
  { id: "advanced", label: "Advanced", Icon: WrenchIcon },
  { id: "about", label: "About", Icon: InfoIcon },
];

const REPO = "https://github.com/JackMechem/open-stomp-manager";
const fileOf = (path: string) => path.split(/[\\/]/).pop() ?? path;

function Switch({ label, description, on, disabled, reason, onChange }: { label: string; description?: string; on: boolean; disabled?: boolean; reason?: string | null; onChange: (on: boolean) => void }) {
  const id = useId();
  // why it can't be switched now, under its description (not only in a tooltip), and read out with it
  const why = disabled && reason ? reason.replace(/…$/, "") + "." : null;
  return (
    <div className={`setting ${disabled ? "setting-disabled" : ""}`}>
      <div className="setting-text">
        {/* a label: clicking the name works the switch too */}
        <label className="setting-label" htmlFor={id}>
          {label}
        </label>
        {(description || why) && (
          <span className="setting-description" id={`${id}-d`}>
            {description}
            {why && <span className="setting-why">{why}</span>}
          </span>
        )}
      </div>
      <button
        id={id}
        className="switch"
        role="switch"
        aria-checked={on}
        aria-describedby={description || why ? `${id}-d` : undefined}
        disabled={disabled}
        title={why ?? undefined}
        onClick={() => onChange(!on)}
      >
        <span className="switch-track">
          <span className="switch-knob" />
        </span>
      </button>
    </div>
  );
}

function Group({ title, description, children }: { title: string; description?: React.ReactNode; children: React.ReactNode }) {
  return (
    <section className="settings-group">
      <div className="settings-group-head">
        <h3>{title}</h3>
        {description && <p>{description}</p>}
      </div>
      {children}
    </section>
  );
}

function ThemePreview({ id }: { id: ThemeId }) {
  // "Match System" shows Graphite with Daylight laid over it, cut diagonally
  const parts: ThemeId[] = id === "system" ? ["graphite", "daylight"] : [id];
  return (
    <span className={`theme-preview ${parts.length > 1 ? "theme-preview-split" : ""}`} aria-hidden>
      {parts.map((p) => (
        <span key={p} className="theme-preview-part" data-theme={p}>
          <span className="tp-side" />
          <span className="tp-main">
            <span className="tp-line tp-line-wide" />
            <span className="tp-blocks">
              <span className="tp-block tp-on" />
              <span className="tp-block" />
              <span className="tp-block tp-on" />
            </span>
          </span>
        </span>
      ))}
    </span>
  );
}

function Appearance() {
  const theme = usePrefs((s) => s.theme);
  const legacy = useUi((s) => s.legacyLayout);
  const phone = usePhone();
  const cssPath = usePrefs((s) => s.cssPath);
  const cssError = usePrefs((s) => s.cssError);
  const [saved, setSaved] = useState<string | null>(null);
  const [saveError, setSaveError] = useState<string | null>(null);

  const choose = async () => {
    const picked = await open({ title: "Choose a Theme File", multiple: false, directory: false, filters: [{ name: "CSS", extensions: ["css"] }] });
    if (typeof picked === "string") setCustomCss(picked);
  };
  const saveStarter = async () => {
    const path = await save({ title: "Save a Starter Theme", defaultPath: "my-theme.css", filters: [{ name: "CSS", extensions: ["css"] }] });
    if (!path) return;
    try {
      await invoke("write_theme", { path, text: STARTER_THEME });
      setSaved(path);
      setSaveError(null);
    } catch (e) {
      setSaveError(String(e));
    }
  };

  return (
    <>
      <Group title="Theme">
        <div className="themes" role="radiogroup" aria-label="Theme">
          {THEMES.map((t) => (
            <button key={t.id} className="theme" role="radio" aria-checked={theme === t.id} onClick={() => setTheme(t.id)}>
              <ThemePreview id={t.id} />
              <span className="theme-name">{t.name}</span>
              <span className="theme-description">{t.description}</span>
            </button>
          ))}
        </div>
      </Group>

      {!phone && (
        <Group title="Layout" description={legacy ? "The pages and tools are in the top bar, and the side has the presets only, at a fixed width." : "The pages, tools and lists are in the side panel, which can be resized and collapsed."}>
          <div className="choice-options" role="radiogroup" aria-label="Layout">
            <button role="radio" aria-checked={legacy} onClick={() => setLegacyLayout(true)}>
              Legacy
            </button>
            <button role="radio" aria-checked={!legacy} onClick={() => setLegacyLayout(false)}>
              Beta
            </button>
          </div>
        </Group>
      )}

      <Group
        title="Customise"
        description={
          <>
            Change any colour of the theme above, or write your own CSS. Changes show straight away and stay on this
            computer.{" "}
            <button className="link" onClick={() => openLink(`${DOCS}themes`)}>
              How to Make a Theme <ArrowSquareOutIcon size={13} />
            </button>
          </>
        }
      >
        <ThemeEditor />
      </Group>

      <Group
        title="CSS File"
        description="Or use a CSS file you edit in another program. It updates whenever you switch back to the app. Your colours and CSS above apply on top of it."
      >
        {cssPath ? (
          <div className="custom-file">
            <FileCssIcon size={26} weight="light" />
            <div className="custom-file-text">
              <span className="custom-file-name">{fileOf(cssPath)}</span>
              <span className="custom-file-path" title={cssPath}>
                {cssPath}
              </span>
            </div>
            <div className="custom-file-actions">
              <button className="button button-small" onClick={() => reloadCustomCss()}>
                <ArrowsClockwiseIcon size={14} /> Reload
              </button>
              <button className="button button-small" onClick={choose}>
                Change…
              </button>
              <button className="button button-small button-quiet" onClick={() => setCustomCss(null)}>
                <XIcon size={14} /> Remove
              </button>
            </div>
          </div>
        ) : (
          <div className="settings-buttons">
            <button className="button" onClick={choose}>
              Choose CSS File…
            </button>
            <button className="button button-quiet" onClick={saveStarter}>
              <FloppyDiskIcon size={14} /> Save a Starter File…
            </button>
          </div>
        )}
        {cssError && <Message tone="bad">{cssError}</Message>}
        {saved && !cssPath && (
          <Message tone="good">
            Saved {fileOf(saved)}.{" "}
            <button className="link" onClick={() => setCustomCss(saved)}>
              Use It Now
            </button>
          </Message>
        )}
        {saveError && <Message tone="bad">{saveError}</Message>}
      </Group>
    </>
  );
}

const centred = (v: number) => `${v - 50 > 0 ? "+" : ""}${v - 50}`;
const trimDb = (v: number) => `${v - 10 > 0 ? "+" : ""}${v - 10} dB`;

function Info({ label, value }: { label: string; value: string | null | undefined }) {
  return (
    <div className="info-row">
      <span>{label}</span>
      <span className={value ? "" : "faint"}>{value || "–"}</span>
    </div>
  );
}

type Via = "auto" | "usb" | "bluetooth";
const VIA_TEXT: Record<Via, string> = {
  auto: "USB when the cable is plugged in, otherwise Bluetooth.",
  usb: "Only over the USB cable.",
  bluetooth: "Only over Bluetooth, even with the USB cable plugged in.",
};

/** How the Manager reaches a pedal on the Open Stomp firmware (fw.rs `Via`, kept between runs). Changing it lets go
 * of a connection the new choice doesn't allow; the Manager then connects the new way by itself. */
function ConnectVia({ stock }: { stock?: boolean }) {
  const [via, setVia] = useState<Via | null>(null);
  useEffect(() => {
    invoke<Via>("fw_via").then(setVia, () => setVia("auto"));
  }, []);
  const choose = (v: Via) => {
    const was = via;
    setVia(v);
    invoke("fw_set_via", { via: v }).catch(() => setVia(was));
  };
  return (
    <div className="setting">
      <div className="setting-text">
        <label className="setting-label" htmlFor="connect-via">
          Connect Over
        </label>
        <span className="setting-description">
          {via ? VIA_TEXT[via] : ""}
          {stock ? " For pedals on the Open Stomp firmware." : ""}
        </span>
      </div>
      <select id="connect-via" className="select" value={via ?? "auto"} disabled={via == null} onChange={(e) => choose(e.target.value as Via)}>
        <option value="auto">Auto</option>
        <option value="usb">USB</option>
        <option value="bluetooth">Bluetooth</option>
      </select>
    </div>
  );
}

/** Disconnect, and Connect after it. */
function LetGo() {
  const released = useFw((s) => s.released);
  const releasing = useReleasing();
  return released ? (
    <button className="button button-primary" onClick={reconnect}>
      <PlugIcon size={14} /> Connect
    </button>
  ) : (
    <button className="button" disabled={releasing} title="Let go of the pedal, so other programs can use it. The Manager stays open" onClick={release}>
      <PlugIcon size={14} /> {releasing ? "Disconnecting…" : "Disconnect"}
    </button>
  );
}

/** Settings › Pedal for a pedal on Open Stomp: its connection is the firmware's own link (fw.rs), not the stock MIDI
 * one, and its settings are on its own pages (issue #57: this page said "No pedal found" while it was connected). */
function OpenStompPedal() {
  const port = useFw((s) => s.port);
  const bluetooth = useFw((s) => s.transport === "bluetooth");
  const version = useFw((s) => s.version);
  return (
    <>
      <Group title="Pedal" description={`Connected over ${bluetooth ? "Bluetooth" : "USB"}.`}>
        <Info label="Model" value={fwModel(version)} />
        <Info label="Port" value={port} />
        <Info label="Firmware" value={version ? `Open Stomp ${version.replace(/ model=\d+$/, "")}` : "Open Stomp"} />
        <ConnectVia />
        <div className="settings-buttons">
          <LetGo />
        </div>
      </Group>
      <Group title="Pedal Settings, Status & Backup" description="On the Open Stomp firmware these have their own pages.">
        <div className="settings-buttons">
          <button
            className="button"
            onClick={() => {
              closeDialog();
              setFwUi({ tab: "settings" });
            }}
          >
            <GearIcon size={15} /> Pedal Settings
          </button>
          <button
            className="button"
            onClick={() => {
              closeDialog();
              goToPage("status");
            }}
          >
            <ClipboardTextIcon size={15} /> Status &amp; Backup
          </button>
        </div>
      </Group>
    </>
  );
}

function Pedal() {
  return (
    <>
      {useFw((s) => s.connected) ? <OpenStompPedal /> : <StockPedal />}
    </>
  );
}

function StockPedal() {
  const conn = useStore((s) => s.sections.conn);
  const d = useStore((s) => s.sections.device);
  const set = d?.settings;
  const editable = (conn?.editable ?? false) && set != null;
  const reason = useReadOnlyReason() ?? (set == null ? "Reading the pedal…" : null);
  const s = conn?.status;
  const port = s?.kind === "connected" ? s.port : "";
  const released = useFw((f) => f.released);
  const state =
    s?.kind === "connected"
      ? `Connected over ${s.bluetooth ? "Bluetooth" : "USB"}${conn?.listenOnly ? ", listening only" : ""}.`
      : s?.kind === "replaying"
        ? undefined // said once, above
        : released
          ? "Disconnected. Other programs can use the pedal; the Manager leaves it alone until you connect again."
        : import.meta.env.VITE_WEB
          ? "No pedal connected. Close this window and choose how to connect at the top of the page."
          : "No pedal found. Plug it in with a USB cable or switch on its Bluetooth; the app connects by itself.";

  return (
    <>
      {!editable && <Message tone="dim">{reason ? `${reason.replace(/…$/, "")}. These settings can't be changed now.` : "Connect your pedal to change these settings."}</Message>}
      <Group title="Connection" description={state}>
        <div className="setting">
          <label className="setting-label" htmlFor="port">
            Port
          </label>
          <select
            id="port"
            className="select"
            value={port}
            disabled={s?.kind === "replaying"}
            onChange={(e) => (e.target.value ? (reconnect(), send({ type: "connect", port: e.target.value })) : release())}
          >
            <option value="">{s?.kind === "replaying" ? "Replaying a capture" : "Not connected"}</option>
            {conn?.ports.map((p) => (
              <option key={p} value={p}>
                {p}
              </option>
            ))}
          </select>
        </div>
        {s?.kind === "connected" && (
          <div className="settings-buttons">
            <button className="button" onClick={() => send({ type: "resync" })}>
              <ArrowsClockwiseIcon size={14} /> Read the Pedal Again
            </button>
            <LetGo />
          </div>
        )}
        {released && (
          <div className="settings-buttons">
            <LetGo />
          </div>
        )}
        <ConnectVia stock />
      </Group>

      <Group title="Input" description="How hot the signal into the pedal is. Turn it down if loud pickups clip.">
        <Slider label="Input Trim" value={set?.inputTrim ?? null} max={20} centred format={trimDb} disabled={!editable} onChange={(v) => send({ type: "setSettings", inputTrim: v })} />
      </Group>

      <Group title="Global EQ" description="Shapes every preset, for the room or amp you play through. Changes made on the pedal itself aren't reported, so these can be out of date.">
        <Slider label="Bass" value={set?.eqBass ?? null} centred format={centred} disabled={!editable} onChange={(v) => send({ type: "setSettings", eqBass: v })} />
        <Slider label="Mid" value={set?.eqMid ?? null} centred format={centred} disabled={!editable} onChange={(v) => send({ type: "setSettings", eqMid: v })} />
        <Slider label="Treble" value={set?.eqTreble ?? null} centred format={centred} disabled={!editable} onChange={(v) => send({ type: "setSettings", eqTreble: v })} />
      </Group>

      <Group title="Wireless & USB">
        <Switch label="Bluetooth" description="Bluetooth MIDI and audio." on={set?.wireless ?? false} disabled={!editable} onChange={(on) => send({ type: "setSettings", wireless: on })} />
        <Switch label="USB Loopback" description="USB audio loopback." on={set?.loopback ?? false} disabled={!editable} onChange={(on) => send({ type: "setSettings", loopback: on })} />
      </Group>

      <Group title="Device">
        <Info label="Product" value={d?.product} />
        <Info label="Firmware" value={d?.firmware} />
        <Info label="Model ID" value={d?.modelId} />
      </Group>
    </>
  );
}

/** A device list: the chosen one stays listed (as not connected) while it's unplugged. */
function DeviceSelect({ id, label, devices, value, onChange }: { id: string; label: string; devices: AudioDevice[] | undefined; value: string | null; onChange: (id: string) => void }) {
  const missing = value != null && devices != null && !devices.some((d) => d.id === value);
  // the label above a full-width list: device names are long, and a native dropdown can't end them with "…"
  return (
    <div className="setting setting-stacked">
      <label className="setting-label" htmlFor={id}>
        {label}
      </label>
      <select
        id={id}
        className="select"
        value={value ?? ""}
        disabled={!devices}
        title={devices?.find((d) => d.id === value)?.name}
        onChange={(e) => onChange(e.target.value)}
      >
        {!devices && <option value="">Looking for devices…</option>}
        {devices && value == null && <option value="">Choose…</option>}
        {missing && <option value={value ?? ""}>Not connected</option>}
        {devices?.map((d) => (
          <option key={d.id} value={d.id}>
            {d.name}
            {d.default ? " (default)" : ""}
          </option>
        ))}
      </select>
    </div>
  );
}

function Audio() {
  const devices = usePassthrough((s) => s.devices);
  const listing = usePassthrough((s) => s.listing);
  const listError = usePassthrough((s) => s.listError);
  const input = usePassthrough((s) => s.input);
  const output = usePassthrough((s) => s.output);
  const volume = usePassthrough((s) => s.volume);
  const starting = usePassthrough((s) => s.starting);
  const pass = usePassthrough((s) => s.pass);
  useEffect(() => void refreshDevices(), []);
  const outputIsPedal = devices?.outputs.find((d) => d.id === output)?.pedal ?? false;
  const inputMissing = input != null && devices != null && !devices.inputs.some((d) => d.id === input);
  const outputMissing = output != null && devices != null && !devices.outputs.some((d) => d.id === output);
  const ready = input != null && output != null && !inputMissing && !outputMissing;
  const status = pass.running
    ? `Playing ${pass.input} on ${pass.output}.`
    : starting
      ? "Starting…"
      : "Set the input and output below first.";

  return (
    <>
      <Group
        title="Passthrough"
        description="Hear the pedal's USB audio on this computer's speakers or headphones. Works with either firmware."
      >
        <Switch
          label="Play Through This Computer"
          description={status}
          on={pass.running}
          disabled={starting || (!pass.running && !ready)}
          onChange={(on) => void (on ? startPassthrough() : stopPassthrough())}
        />
        <DeviceSelect id="pass-input" label="Input" devices={devices?.inputs} value={input} onChange={(id) => setDevice("input", id)} />
        <DeviceSelect id="pass-output" label="Output" devices={devices?.outputs} value={output} onChange={(id) => setDevice("output", id)} />
        <div className="settings-buttons">
          <button className="button button-small" disabled={listing} onClick={() => void refreshDevices()}>
            <ArrowsClockwiseIcon size={14} /> Refresh Devices
          </button>
        </div>
        <Slider label="Volume" value={volume} format={volumeText} disabled={false} onChange={setVolume} />
        {pass.error && <Message tone="bad">{pass.error} Passthrough is off.</Message>}
        {listError && <Message tone="bad">{listError}</Message>}
        {outputIsPedal && <Message tone="warn">That output is the pedal itself: choose your speakers or headphones to hear it on the computer.</Message>}
        {inputMissing && <Message tone="dim">The input isn't connected. Plug the pedal in, then Refresh Devices.</Message>}
        {pass.running && (
          <div className="pass-info">
            {pass.format}
            {pass.latencyMs != null && <> · about {Math.round(pass.latencyMs / 5) * 5} ms behind</>}
            {pass.underruns > 0 && <> · {pass.underruns} dropout{pass.underruns > 1 ? "s" : ""}</>}
            {devices && <> · {devices.host}</>}
          </div>
        )}
      </Group>
    </>
  );
}

const GUIDE: { page: string; title: string; about: string }[] = [
  { page: "", title: "Getting Started", about: "What the app does and a tour of it" },
  { page: "connect", title: "Connect Your Pedal", about: "USB and Bluetooth, and what to do if it isn't found" },
  { page: "presets", title: "Presets", about: "Choosing, saving and renaming presets" },
  { page: "signal-chain", title: "Signal Chain & Effects", about: "Blocks, models, knobs and the order of effects" },
  { page: "nam-and-irs", title: "Models & IRs", about: "Putting your own amp captures and cabinets on the pedal" },
  { page: "tuner-looper-drums", title: "Tuner, Looper & Drums", about: "Using them from the pedal and from this app" },
  { page: "backup", title: "Backup & Restore", about: "Preset files and whole-pedal backups" },
  { page: "settings", title: "Pedal Settings", about: "The settings on the pedal itself, such as input, EQ and Bluetooth" },
  { page: "passthrough", title: "Passthrough", about: "Hearing the pedal through the computer's speakers" },
  { page: "themes", title: "Custom Themes", about: "Making your own look with a CSS file" },
  { page: "troubleshooting", title: "Troubleshooting", about: "Common problems and fixes" },
];

const SHORTCUTS: [string, string][] = [
  ["Ctrl+M", "Models & IRs"],
  ["Ctrl+F", "Search presets"],
  ["Ctrl+S", "Save the active preset"],
  ["Ctrl+,", "App Settings"],
  ["Ctrl+L", "Activity log"],
  ["Ctrl+\\", "Side panel (Beta layout)"],
  ["F6", "Page to presets or side panel, and back"],
  ["Alt+← / →", "Move the focused block along the chain"],
  ["Shift while dragging", "Turn a knob finely"],
  ["Double-click a knob", "Back to the middle"],
];

function Help() {
  return (
    <>
      <Group title="User Guide" description="Every part of the app, explained on open-stomp.dev.">
        <ul className="guide">
          {GUIDE.map((g) => (
            <li key={g.page}>
              <button className="guide-link" onClick={() => openLink(DOCS + g.page)}>
                <span className="guide-title">{g.title}</span>
                <span className="guide-about">{g.about}</span>
                <ArrowSquareOutIcon size={15} />
              </button>
            </li>
          ))}
        </ul>
      </Group>
      <Group title="Keyboard Shortcuts" description="On a Mac, use ⌘ for Ctrl.">
        <dl className="shortcuts">
          {SHORTCUTS.map(([keys, what]) => (
            <div key={keys}>
              <dt>{keys}</dt>
              <dd>{what}</dd>
            </div>
          ))}
        </dl>
      </Group>
      <Group title="Something Wrong?" description="Tell us what happened and which pedal firmware you have.">
        <div className="settings-buttons">
          <button className="button" onClick={() => openLink(`${REPO}/issues`)}>
            <ArrowSquareOutIcon size={15} /> Report a Problem
          </button>
        </div>
      </Group>
    </>
  );
}

/** The questions turned off with "Don't ask again" (dialogs.ts), all asked again with one button. */
function Questions() {
  const skipped = useSkippedCount();
  return (
    <Group title="Confirmations" description="Questions you turned off with “Don't ask again” now go ahead without asking. Ask Again brings them all back.">
      <div className="settings-buttons">
        <button className="button" disabled={skipped === 0} onClick={askAllAgain}>
          Ask Again
        </button>
        <span className="setting-description">{skipped === 0 ? "None turned off." : `${skipped} turned off.`}</span>
      </div>
    </Group>
  );
}

function Advanced() {
  const conn = useStore((s) => s.sections.conn);
  const showLog = useUi((s) => s.showLog);
  const replaying = conn?.status.kind === "replaying";
  return (
    <>
      <Group title="Pedal Communication">
        <Switch
          label="Listen Only"
          description="Never send anything to the pedal. The app still shows what the pedal does."
          on={conn?.listenOnly ?? false}
          onChange={(on) => send({ type: "setListenOnly", on })}
        />
        <Switch label="Activity Log" description="Every message to and from the pedal, in a panel on the right (Ctrl+L)." on={showLog} onChange={setShowLog} />
      </Group>
      <Questions />
      <Group title="Replay a Capture" description="Play back a recorded session instead of a pedal, for testing and for bug reports.">
        <div className="settings-buttons">
          {replaying ? (
            <button className="button" onClick={() => send({ type: "stopReplay" })}>
              Stop Replay
            </button>
          ) : (
            <button className="button" onClick={() => openDialog({ kind: "replay" })}>
              Replay Capture…
            </button>
          )}
        </div>
      </Group>
    </>
  );
}

function updateStatus(u: UpdateState | undefined): string | null {
  switch (u?.kind) {
    case "checking":
      return "Checking…";
    case "upToDate":
      return "You have the latest version.";
    case "available":
      return `Version ${u.version} is available.`;
    case "downloading":
    case "ready":
    case "installing":
      return `Updating to ${u.version}.`;
    case "failed":
      return u.message;
    default:
      return null;
  }
}

function About() {
  const version = useStore((s) => s.sections.catalog?.appVersion);
  const lib = useStore((s) => s.sections.catalog?.libVersion);
  const u = useStore((s) => s.sections.update);
  const busy = u?.kind === "checking" || u?.kind === "downloading" || u?.kind === "ready" || u?.kind === "installing";
  const status = updateStatus(u);
  const channel = usePrefs((p) => p.updateChannel);
  return (
    <>
      <div className="about">
        <span className="brand-mark about-mark" aria-hidden />
        <div>
          <h3 className="about-name">Open Stomp Manager</h3>
          <p className="about-version">
            Version {version ?? "–"}, open-stomp library {lib ?? "–"}
          </p>
        </div>
      </div>
      <Group title="Updates">
        <div className="setting">
          <div className="setting-text">
            <label className="setting-label" htmlFor="update-channel">
              Update Channel
            </label>
            <span className="setting-description">
              {channel === "beta"
                ? "New Manager and firmware versions as soon as they're out, to try new features early. They may have bugs."
                : "Stable versions only. Choose Beta to try new features early, before they are released to everyone."}
            </span>
          </div>
          <select id="update-channel" className="select" value={channel} disabled={busy} onChange={(e) => void setUpdateChannel(e.target.value as UpdateChannel)}>
            <option value="stable">Stable</option>
            <option value="beta">Beta</option>
          </select>
        </div>
        <div className="settings-buttons">
          <button
            className="button"
            disabled={busy}
            onClick={() => {
              send({ type: "checkUpdates" });
              void checkRelease(); // and the newest Open Stomp firmware (fwRelease.ts)
            }}
          >
            <ArrowsClockwiseIcon size={15} /> Check for Updates
          </button>
          {u?.kind === "available" && (
            <button className="button button-primary" onClick={() => send({ type: "openRelease" })}>
              Get Version {u.version}
            </button>
          )}
        </div>
        {status && <Message announced={u?.kind === "upToDate"} tone={u?.kind === "failed" ? "bad" : "dim"}>{status}</Message>}
      </Group>
      <Group title="Links">
        <div className="settings-buttons">
          <button className="button" onClick={() => openLink("https://open-stomp.dev/")}>
            <ArrowSquareOutIcon size={15} /> Website
          </button>
          <button className="button" onClick={() => openLink(`${DOCS}changelog`)}>
            <ArrowSquareOutIcon size={15} /> What's New
          </button>
          <button className="button" onClick={() => openLink(REPO)}>
            <ArrowSquareOutIcon size={15} /> Source Code
          </button>
        </div>
      </Group>
      <p className="about-license">Free and open source, under the MIT or Apache 2.0 licence.</p>
    </>
  );
}

export default function Settings({ section }: { section: SettingsSection }) {
  const Section = { appearance: Appearance, pedal: Pedal, audio: Audio, help: Help, advanced: Advanced, about: About }[section];
  // on Open Stomp the pedal's settings are on its own tab: this section is only its connection, and says so
  const fw = useFw((s) => s.connected);
  const labelOf = (id: SettingsSection, label: string) => (id === "pedal" && fw ? "Connection" : label);
  const iconOf = (id: SettingsSection, Icon: typeof PlugIcon) => (id === "pedal" && fw ? PlugIcon : Icon);
  const title = labelOf(section, SECTIONS.find((s) => s.id === section)!.label);
  return (
    <Modal title="App Settings" onClose={closeDialog} className="settings" bare>
      <div className="settings-body">
        <nav className="settings-nav" aria-label="Settings sections">
          <h2 className="settings-heading">App Settings</h2>
          {SECTIONS.map(({ id, label, Icon }) => {
            const NavIcon = iconOf(id, Icon);
            return (
              <button key={id} aria-current={id === section ? "page" : undefined} onClick={() => openSettings(id)}>
                <NavIcon size={17} />
                {labelOf(id, label)}
              </button>
            );
          })}
          {/* Install firmware: a page of its own (with its intro), not a section here; on any pedal, or none. At the
              bottom of the list, away from the everyday sections. */}
          <button
            className="settings-nav-bottom"
            title="Put the Open Stomp firmware on the pedal, update it, or put the original SORAN firmware back"
            onClick={() => {
              closeDialog();
              openInstall(true);
            }}
          >
            <CpuIcon size={17} />
            Firmware
          </button>
        </nav>
        <div className="settings-content" key={section}>
          <div className="settings-top">
            <h2 className="settings-title">{title}</h2>
            <CloseButton onClose={closeDialog} />
          </div>
          <Section />
        </div>
      </div>
    </Modal>
  );
}
