// The tuner for someone who can't see the needle: a switch in the tuner popup (either firmware) that has a screen reader
// say the note, and Flat, Sharp or In tune with the cents. Off unless turned on; remembered on this computer.
import { useEffect, useRef } from "react";
import { announce } from "../announce";
import { setSpeakTuning, usePrefs } from "../prefs";

/** How often the reading is looked at, and how long a note or a state must hold before it's said. */
const LOOK_MS = 100;
const HOLD_MS = 400;
/** At least this long between two messages, so they never queue up behind the string. */
const GAP_MS = 1500;
/** Still flat (or sharp): said again only once it has moved this far. */
const MOVED = 5;
/** No note for this long: the string was let go, and the same note is said again when it's played again. */
const QUIET_MS = 700;

// (no lookbehind: Safari before 16.4 can't read one, and the page doesn't start)
const spokenNote = (note: string) => note.replace(/^([A-G])[#♯]/, "$1 sharp ").replace(/^([A-G])[b♭]/, "$1 flat ").trim();

export default function SpokenTuning({ note, cents }: { note: string | null; cents: number | null }) {
  const on = usePrefs((p) => p.speakTuning);
  const reading = useRef({ note, cents });
  reading.current = { note, cents };
  useEffect(() => {
    if (!on) return;
    let held = { key: "", since: 0 };
    let said = { key: "", cents: 0, at: -Infinity };
    let heard = 0;
    const t = setInterval(() => {
      const { note, cents } = reading.current;
      const now = performance.now();
      if (note == null || cents == null) {
        if (now - heard > QUIET_MS) said = { ...said, key: "" };
        held = { key: "", since: 0 };
        return;
      }
      heard = now;
      const inTune = Math.abs(cents) <= 5;
      const key = `${note} ${inTune ? "in tune" : cents < 0 ? "flat" : "sharp"}`;
      if (key !== held.key) held = { key, since: now };
      if (now - held.since < HOLD_MS || now - said.at < GAP_MS) return;
      if (key === said.key && (inTune || Math.abs(cents - said.cents) < MOVED)) return;
      said = { key, cents, at: now };
      announce(`${spokenNote(note)}, ${inTune ? "in tune" : `${Math.abs(cents)} cents ${cents < 0 ? "flat" : "sharp"}`}`);
    }, LOOK_MS);
    return () => clearInterval(t);
  }, [on]);
  return (
    <button className="switch" role="switch" aria-checked={on} title="A screen reader says the note, and how flat or sharp it is, as you tune" onClick={() => setSpeakTuning(!on)}>
      <span className="switch-track">
        <span className="switch-knob" />
      </span>
      Speak Tuning
    </button>
  );
}
