// Custom firmware (build 202): the pedal's update mode, which every install needs: is it whole, and putting its spare copy in its place.

import { WrenchIcon } from "@phosphor-icons/react";
import { ask } from "../dialogs";
import { fwJob, useFw } from "../fw";
import { Message } from "./Modal";

const TEXT = {
  ok: "Update mode is fine.",
  spare: "Update mode is fine. Its spare copy on the pedal isn't the usual one, so it couldn't be repaired from it.",
  other: "This pedal has a version of update mode that Open Stomp doesn't know, so it can't tell whether it is whole.",
} as const;

/** `onlyBad`: nothing unless it is damaged (the Install page). */
export default function FwLoader({ onlyBad = false }: { onlyBad?: boolean }) {
  const loader = useFw((s) => s.loader);
  const usb = useFw((s) => s.transport === "usb");
  const busy = useFw((s) => s.busy != null);
  if (loader == null || (onlyBad && loader !== "damaged")) return null;
  const repair = async () => {
    const text = "The pedal puts its own spare copy of update mode in place of the damaged one, then checks it. It takes a few seconds: don't switch the pedal off or unplug it meanwhile.";
    if (await ask({ title: "Repair Update Mode?", text, yes: "Repair" })) fwJob({ type: "loaderRepair" });
  };
  return (
    <section className="settings-group">
      <div className="settings-group-head">
        <h3>Update Mode</h3>
        <p>What starts with both footswitches held, to install firmware. The pedal checks it each time it starts.</p>
      </div>
      {loader === "damaged" ? (
        <>
          <Message tone="bad">Update mode is damaged. Repair it before you install any firmware: without it, a failed install couldn't be repeated.</Message>
          <div className="settings-buttons">
            <button className="button button-primary" disabled={busy || !usb} onClick={() => void repair()}>
              <WrenchIcon size={15} /> Repair Update Mode…
            </button>
          </div>
          {!usb && <p className="faint">This needs the USB cable.</p>}
        </>
      ) : (
        <p className="faint">{TEXT[loader]}</p>
      )}
    </section>
  );
}
