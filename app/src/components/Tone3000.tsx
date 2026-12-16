// TONE3000 (t3k.rs): Browse TONE3000 on Models & IRs. A short note on what it is, then TONE3000's own catalog in the
// browser; the tone picked comes back here with its creator and licence, the user ticks the models to bring, and they
// go into the usual pack import (its preview names them and picks the slots). Powered by TONE3000, as its terms ask.

import { ArrowSquareOutIcon, SpeakerHifiIcon, WaveformIcon } from "@phosphor-icons/react";
import { invoke } from "@tauri-apps/api/core";
import { useState } from "react";
import { fwJob, useFw, type FwKind } from "../fw";
import { openLink } from "../store";
import { Message, Modal } from "./Modal";
import tone3000Logo from "../assets/tone3000/tone3000-logo.svg";
import t3kMark from "../assets/tone3000/t3k-logo.svg";
import "./Tone3000.css";

/** TONE3000's full logo (their brand assets, unchanged): where TONE3000 is first shown, as their design rules ask. */
export function Tone3000Logo({ className = "" }: { className?: string }) {
  return <img className={`t3k-wordmark ${className}`} src={tone3000Logo} alt="TONE3000" />;
}

interface Model {
  id: string;
  name: string;
  size: string;
  url: string;
}
interface Picked {
  id: string;
  title: string;
  creator: string;
  license: string;
  url: string;
  image: string | null;
  gear: string;
  models: Model[];
}

const LICENSES: Record<string, string> = {
  t3k: "TONE3000 licence",
  "cc-by": "CC BY",
  "cc-by-sa": "CC BY-SA",
  "cc-by-nc": "CC BY-NC (not for commercial use)",
  "cc-by-nc-sa": "CC BY-NC-SA (not for commercial use)",
  "cc-by-nd": "CC BY-ND",
  "cc-by-nc-nd": "CC BY-NC-ND (not for commercial use)",
  cco: "CC0 (public domain)",
};
const SIZES: Record<string, string> = { standard: "Standard", lite: "Lite", feather: "Feather", nano: "Nano", custom: "Custom" };

type Stage = { at: "intro" } | { at: "waiting" } | { at: "picked"; tone: Picked } | { at: "downloading"; tone: Picked } | { at: "failed"; why: string };

export function Tone3000Dialog({ kind, onClose }: { kind: FwKind; onClose: () => void }) {
  const [stage, setStage] = useState<Stage>({ at: "intro" });
  const [chosen, setChosen] = useState<Set<string>>(new Set());
  const busy = useFw((s) => s.busy != null);
  const what = kind === "nam" ? "amp and pedal captures (NAM)" : "cabinet IRs";

  const pick = async () => {
    setStage({ at: "waiting" });
    try {
      const tone = await invoke<Picked>("t3k_pick", { kind });
      setChosen(new Set(tone.models.map((m) => m.id)));
      setStage({ at: "picked", tone });
    } catch (e) {
      setStage({ at: "failed", why: String(e) });
    }
  };
  const close = () => {
    if (stage.at === "waiting") void invoke("t3k_cancel");
    onClose();
  };
  const bring = async (tone: Picked) => {
    setStage({ at: "downloading", tone });
    try {
      const folder = await invoke<string>("t3k_download", { kind, title: tone.title, models: tone.models.filter((m) => chosen.has(m.id)) });
      fwJob({ type: "previewPacks", paths: [folder] });
      onClose();
    } catch (e) {
      setStage({ at: "failed", why: String(e) });
    }
  };

  return (
    <Modal title="TONE3000" onClose={close} className="t3k">
      <div className="form">
        {stage.at === "intro" && (
          <>
            <Tone3000Logo className="t3k-intro-logo" />
            <p>
              Open Stomp Manager works with TONE3000, a library of {what} made by players. Pick a tone on tone3000.com in your browser (sign in or make a free
              account there); its models come back here to import into the pedal.
            </p>
          </>
        )}
        {stage.at === "waiting" && <p>Pick a tone on TONE3000 in your browser. This waits until you do.</p>}
        {(stage.at === "picked" || stage.at === "downloading") && <ToneCard tone={stage.tone} chosen={chosen} setChosen={setChosen} disabled={stage.at === "downloading"} />}
        {stage.at === "picked" && stage.tone.models.length === 0 && (
          <Message tone="warn">This tone has no {kind === "nam" ? "A2 NAM models (the kind the pedal plays)" : "IRs"} to download.</Message>
        )}
        {stage.at === "failed" && <Message tone="bad">{stage.why}</Message>}
        <p className="t3k-powered">
          <img className="t3k-mark" src={t3kMark} alt="" />
          Powered by{" "}
          <button className="link" onClick={() => openLink("https://www.tone3000.com")}>
            TONE3000 <ArrowSquareOutIcon size={12} />
          </button>
        </p>
        <footer>
          <button type="button" className="button" onClick={close}>
            Cancel
          </button>
          {(stage.at === "intro" || stage.at === "failed") && (
            <button type="button" className="button button-primary" onClick={() => void pick()}>
              {stage.at === "failed" ? "Try Again" : "Browse TONE3000"}
            </button>
          )}
          {stage.at === "picked" && (
            <>
              <button type="button" className="button" onClick={() => void pick()}>
                Pick Another
              </button>
              <button type="button" className="button button-primary" disabled={busy || chosen.size === 0} onClick={() => void bring(stage.tone)}>
                Import {chosen.size}…
              </button>
            </>
          )}
          {stage.at === "downloading" && (
            <button type="button" className="button button-primary" disabled>
              Downloading…
            </button>
          )}
        </footer>
      </div>
    </Modal>
  );
}

/** The tone's picture, or (none, or it won't load) a tile of our own: a waveform for captures, a speaker for IRs. */
function ToneImage({ src, ir }: { src: string | null; ir: boolean }) {
  const [failed, setFailed] = useState(false);
  if (src && !failed) return <img className="t3k-image" src={src} alt="" onError={() => setFailed(true)} />;
  const Icon = ir ? SpeakerHifiIcon : WaveformIcon;
  return (
    <span className="t3k-image t3k-image-none" aria-hidden>
      <Icon size={26} />
    </span>
  );
}

function ToneCard({ tone, chosen, setChosen, disabled }: { tone: Picked; chosen: Set<string>; setChosen: (s: Set<string>) => void; disabled: boolean }) {
  const toggle = (id: string) => {
    const s = new Set(chosen);
    if (s.has(id)) s.delete(id);
    else s.add(id);
    setChosen(s);
  };
  return (
    <div className="t3k-tone">
      <div className="t3k-head">
        <ToneImage src={tone.image} ir={tone.gear === "cab" || tone.gear === "ir"} />
        <div>
          <button className="link t3k-title" onClick={() => openLink(tone.url)}>
            {tone.title} <ArrowSquareOutIcon size={13} />
          </button>
          <p className="faint">
            by {tone.creator || "unknown"} · {LICENSES[tone.license] ?? tone.license}
          </p>
        </div>
      </div>
      {tone.models.length > 0 && (
        <ul className="t3k-models">
          {tone.models.map((m) => (
            <li key={m.id}>
              <label>
                <input type="checkbox" checked={chosen.has(m.id)} disabled={disabled} onChange={() => toggle(m.id)} />
                <span>{m.name || "Unnamed"}</span>
                {m.size && <span className="faint">{SIZES[m.size] ?? m.size}</span>}
              </label>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
