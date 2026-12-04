import { BluetoothIcon, CassetteTapeIcon, CubeIcon, GearSixIcon, MetronomeIcon, StopIcon, GaugeIcon, UsbIcon } from "@phosphor-icons/react";
import { send, useStore } from "../store";
import type { Conn } from "../types";
import { openDialog, openSettings, useUi, type Tool } from "../ui";
import { showTool } from "./Tools";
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
  if (!conn) return null;
  const { tone, text } = statusText(conn);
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
        {text}
        {via && (
          <span className="status-via">
            {s.kind === "connected" && s.bluetooth ? <BluetoothIcon size={14} /> : <UsbIcon size={14} />}
            {via}
          </span>
        )}
      </button>
      {s.kind === "replaying" && (
        <button className="icon-button" title="Stop the replay" onClick={() => send({ type: "stopReplay" })}>
          <StopIcon size={15} weight="fill" />
        </button>
      )}
    </div>
  );
}

/** Opens the tuner, looper or drum machine; its light is on while that tool is running on the pedal. */
function Tools() {
  const extras = useStore((s) => s.sections.extras);
  const editable = useStore((s) => s.sections.conn?.editable ?? false);
  const open = useUi((s) => s.tool);
  const tools: { tool: Tool; label: string; Icon: typeof GaugeIcon; on: boolean }[] = [
    { tool: "tuner", label: "Tuner", Icon: GaugeIcon, on: extras?.tuner.active ?? false },
    { tool: "looper", label: "Looper", Icon: CassetteTapeIcon, on: (extras?.looper.state ?? 0) !== 0 && extras?.looper.state !== 4 },
    { tool: "drums", label: "Drums", Icon: MetronomeIcon, on: extras?.drum.playing ?? false },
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

export default function TopBar() {
  const modelsOpen = useUi((s) => s.dialog?.kind === "models");
  return (
    <header className="topbar">
      <div className="brand">
        <span className="brand-mark" aria-hidden />
        <span className="brand-name">Open Stomp</span>
      </div>

      <div className="topbar-end">
        <Tools />
        <button className="tool-button" aria-pressed={modelsOpen} title="Models (Ctrl+M)" onClick={() => openDialog({ kind: "models" })}>
          <CubeIcon size={17} />
          Models
        </button>
        <span className="topbar-divider" />
        <Status />
        <button className="icon-button" title="Settings (Ctrl+,)" aria-label="Settings" onClick={() => openSettings()}>
          <GearSixIcon size={19} />
        </button>
      </div>
    </header>
  );
}
