// The Editor page: the active preset, its signal chain and the controls of the selected block.

import { ArrowSquareOutIcon, GearSixIcon, PlugsConnectedIcon, PlugsIcon } from "@phosphor-icons/react";
import { useEffect, useState } from "react";
import { useFw } from "../fw";
import { reconnect } from "../released";
import { openLink, send, useEditable, useStore } from "../store";
import { DOCS } from "../text";
import { openSettings } from "../ui";
import Chain from "./Chain";
import CurrentPreset from "./CurrentPreset";
import Detail from "./Detail";
import "./Editor.css";

/** Shown until the active preset is known. */
function Waiting() {
  const conn = useStore((s) => s.sections.conn);
  const kind = conn?.status.kind ?? "disconnected";
  const sync = conn?.sync;
  const syncing = sync != null && sync.total > 0 && sync.done < sync.total;

  const released = useFw((s) => s.released);

  if (kind === "disconnected" && released) {
    return (
      <div className="waiting">
        <PlugsIcon size={40} weight="light" />
        <h1>Disconnected</h1>
        <p>Other programs can use the pedal now. The Manager leaves it alone until you connect again.</p>
        <div className="waiting-actions">
          <button className="button button-primary" onClick={reconnect}>
            <PlugsConnectedIcon size={15} /> Connect
          </button>
        </div>
      </div>
    );
  }
  if (kind === "disconnected") {
    return (
      <div className="waiting">
        <PlugsIcon size={40} weight="light" />
        <h1>Connect Your Pedal</h1>
        <p>
          Plug the Dual Stomp in with a USB cable, or switch on its Bluetooth.{" "}
          {import.meta.env.VITE_WEB ? "Then choose how to connect at the top of the page." : "The app finds it by itself."}
        </p>
        <div className="waiting-actions">
          <button className="button" onClick={() => openLink(`${DOCS}connect`)}>
            <ArrowSquareOutIcon size={15} /> Connection Guide
          </button>
          <button className="button button-quiet" onClick={() => openSettings("pedal")}>
            <GearSixIcon size={15} /> Connection Settings
          </button>
        </div>
      </div>
    );
  }
  const [title, body] =
    kind === "replaying"
      ? ["Replaying a Capture", "The preset shows at the first preset change in the capture."]
      : syncing
        ? ["Reading Your Pedal", "Loading presets, models and settings. This takes a few seconds."]
        : ["Waiting for the Pedal", "Change the preset on the pedal to show it here."];
  return (
    <div className="waiting">
      <h1>{title}</h1>
      <p>{body}</p>
      {syncing && (
        <div className="waiting-bar">
          <span style={{ width: `${(sync.done / sync.total) * 100}%` }} />
        </div>
      )}
    </div>
  );
}

/** Module numbers below this are the eight effect blocks; the looper and drums follow. */
const EFFECTS = 8;
const AMP = 1;

export default function Editor() {
  const known = useStore((s) => s.sections.presets?.current != null);
  const followed = useStore((s) => s.sections.live?.followed ?? AMP);
  const editable = useEditable();
  const [selected, setSelected] = useState(() => (followed < EFFECTS ? followed : AMP));

  // the selection follows the block the pedal shows; the looper and drums open as popups (Tools.tsx)
  useEffect(() => {
    if (followed < EFFECTS) setSelected(followed);
  }, [followed]);

  if (!known) return <Waiting />;

  // like the official app, selecting a block also turns the pedal's display to its page
  const pick = (m: number) => {
    setSelected(m);
    if (editable && m !== followed) send({ type: "showPage", module: m });
  };

  return (
    <div className="editor">
      <CurrentPreset />
      <Chain selected={selected} onPick={pick} />
      <Detail module={selected} />
    </div>
  );
}
