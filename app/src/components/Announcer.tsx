// The live region (announce.ts), always on the page, and the app-wide news it carries: the connection, long jobs and
// how they ended.

import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import { announce, announcements, subscribeAnnouncements, useAnnounce } from "../announce";
import { useFw } from "../fw";
import { useStore } from "../store";

/** `value` once it has stayed the same for `ms`: a connection found on MIDI, then as Open Stomp, is one connection; a job
 * done at once is only its result. */
function useSettled<T>(value: T, ms: number): T {
  const [settled, setSettled] = useState(value);
  useEffect(() => {
    const t = setTimeout(() => setSettled(value), ms);
    return () => clearTimeout(t);
  }, [value, ms]);
  return settled;
}

function useConnectionNews() {
  const fw = useFw((s) => s.connected);
  const stock = useStore((s) => s.sections.conn?.status.kind === "connected");
  const syncing = useStore((s) => {
    const c = s.sections.conn;
    return c?.status.kind === "connected" && c.sync.total > 0 && c.sync.done < c.sync.total;
  });
  const now = useSettled(fw ? "open-stomp" : !stock ? "none" : syncing ? "reading" : "ready", 700);
  const last = useRef<string>("none");
  useEffect(() => {
    const was = last.current;
    last.current = now;
    if (now === was) return;
    if (now === "none") announce("Pedal disconnected");
    else if (now === "open-stomp") announce("Pedal connected");
    else if (now === "reading") announce(was === "none" ? "Pedal connected. Reading your pedal" : "Reading your pedal");
    else announce(was === "reading" ? "Finished reading your pedal" : "Pedal connected");
  }, [now]);
}

function useJobNews() {
  // the stock firmware's imports, and presets being imported or moved
  const imp = useStore((s) => s.sections.import);
  const job = imp?.job;
  useAnnounce(job ? `Importing ${job.name} into ${job.kind === "amp" ? "User Amp" : "User IR"} slot ${job.slot + 1}` : null);
  useAnnounce(imp?.outcome?.text, imp?.outcome?.error);
  const restore = useStore((s) => s.sections.restore);
  useAnnounce(restore?.job ? (restore.job.stage === "writing" ? "Writing to the pedal" : "Converting the models") : null);
  useAnnounce(restore?.outcome?.text, restore?.outcome?.error);

  // Open Stomp: a job once it takes a moment (its text then counts files and percent, which isn't said), then its result
  const busy = useSettled(
    useFw((s) => s.busy != null),
    800,
  );
  const text = useRef<string | null>(null);
  text.current = useFw((s) => s.busy);
  useEffect(() => {
    if (busy && text.current) announce(text.current);
  }, [busy]);
  const message = useFw((s) => s.message);
  useAnnounce(message?.text, message?.error);
}

export default function Announcer() {
  useConnectionNews();
  useJobNews();
  const said = useSyncExternalStore(subscribeAnnouncements, announcements);
  return (
    <div className="sr-only" data-announcer>
      {[false, true].map((alert) => (
        <div key={String(alert)} role={alert ? "alert" : "status"} aria-live={alert ? "assertive" : "polite"} aria-atomic="false" aria-relevant="additions">
          {said
            .filter((a) => a.alert === alert)
            .map((a) => (
              <p key={a.id}>{a.text}</p>
            ))}
        </div>
      ))}
    </div>
  );
}
