// The pedal's tuner with the custom firmware: a popup while it is on (switched on here, by the footswitches or by
// MIDI), with the reading from the status line (tuner=, tun_note, tun_cents, tun_hz, tun_live: firmware v39), and
// the top bar's button to switch it.

import { GaugeIcon } from "@phosphor-icons/react";
import { fwJob, num, useFw, useFwStatus } from "../fw";
import { Modal } from "./Modal";
import SpokenTuning from "./SpokenTuning";
import { CentsMeter } from "./Tools";
import "./Tools.css";
import { useLegacyLayout } from "./SideContent";

const useTunerOn = () => useFwStatus().tuner === "1";

/** The top bar's Tuner button. */
export function FwTunerButton() {
  const legacy = useLegacyLayout();
  const on = useTunerOn();
  const busy = useFw((s) => s.busy != null);
  const known = useFwStatus().tuner != null;
  if (!known) return null;
  return (
    <button className="tool-button" aria-pressed={on} disabled={busy} title={legacy ? "The pedal's tuner" : undefined} onClick={() => fwJob({ type: "tuner", on: !on })}>
      <GaugeIcon size={17} />
      <span className="tool-label">Tuner</span>
    </button>
  );
}

/** The tuner popup: open while the pedal's tuner is on; closing it switches the tuner off. */
export function FwTunerPopup() {
  const f = useFwStatus();
  if (f.tuner !== "1") return null;
  const note = f.tun_note && f.tun_note !== "-" ? f.tun_note : null;
  const live = f.tun_live === "1" && note != null;
  const raw = num(f, "tun_cents");
  const cents = raw == null ? null : Math.round(raw);
  const hz = num(f, "tun_hz");
  const inTune = live && cents != null && Math.abs(cents) <= 5;
  const status = inTune ? "In tune" : (cents ?? 0) < 0 ? "Flat" : "Sharp";
  const off = () => fwJob({ type: "tuner", on: false });
  return (
    <Modal title="Tuner" onClose={off} className="tool-popup tool-popup-tuner">
      <div className="tool">
        <div className={`tuner ${inTune ? "tuner-in" : ""}`}>
          {live ? (
            <>
              <span className="tuner-note">{note}</span>
              <div className="tuner-read">
                <span className="tuner-cents">{cents != null ? `${cents > 0 ? "+" : ""}${cents} cents` : ""}</span>
                <span className="tuner-status">
                  {status}
                  {hz != null && hz > 0 ? ` · ${hz.toFixed(1)} Hz` : ""}
                </span>
              </div>
            </>
          ) : (
            <span className="tuner-idle">Play a string</span>
          )}
        </div>
        <CentsMeter cents={cents} live={live} />
        <div className="tool-buttons tool-end tuner-foot">
          <SpokenTuning note={live ? note : null} cents={cents} />
          <button className="button" onClick={off}>
            Turn Off
          </button>
        </div>
      </div>
    </Modal>
  );
}
