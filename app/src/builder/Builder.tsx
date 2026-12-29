// Effect Builder: draw an effect from boxes and wires, hear it, and put it on the pedal as a module. The page; the drawing
// itself is Canvas.tsx, what it becomes is compile.ts, and listening to it is listen.ts.
import { useEffect, useRef, useState } from "react";
import { ArrowClockwiseIcon, ArrowCounterClockwiseIcon, CaretDownIcon, FolderOpenIcon, MagnifyingGlassIcon, PlayIcon, StopIcon, TrashIcon, TrayArrowDownIcon, WarningIcon } from "@phosphor-icons/react";
import { invoke } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import { useFw, type FxFile } from "../fw";
import { ask } from "../dialogs";
import { sizeText } from "../fwModules";
import BackLink from "../components/BackLink";
import { InstallDialog, type Picked } from "../components/FwEffects";
import { Message, Modal } from "../components/Modal";
import Canvas, { addFromList, BoxList } from "./Canvas";
import { emptyEffect, KINDS, newId, readEffect, type Kind } from "./effect";
import { EXAMPLES } from "./examples";
import { build, check, hear, play, setOn, setVolume, stop, useFile, useListen, type Check, type Source } from "./listen";
import { closeBuilder, edit, forget, getBuilder, keepNow, openEffect, openSaved, redo, savedEffects, undo, useBuilder } from "./store";
import "./Builder.css";

const fileName = (name: string) => name.trim().toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "") || "effect";

export default function Builder() {
  const effect = useBuilder((s) => s.effect), past = useBuilder((s) => s.past.length), future = useBuilder((s) => s.future.length), unsaved = useBuilder((s) => s.unsaved);
  const connected = useFw((s) => s.connected), modules = useFw((s) => s.modules != null), bluetooth = useFw((s) => s.transport === "bluetooth"), busy = useFw((s) => s.busy != null);
  const [query, setQuery] = useState("");
  const [state, setState] = useState<Check | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [opening, setOpening] = useState(false);
  const [picked, setPicked] = useState<Picked | null>(null);
  const [working, setWorking] = useState(false);

  useEffect(() => {
    hear(effect);
    let on = true;
    check(effect).then((c) => on && setState(c), (e) => on && setError(`Couldn't check the effect: ${(e as Error).message}`));
    return () => void (on = false);
  }, [effect]);
  useEffect(() => stop, []);
  useEffect(() => setError(null), [effect.id]);

  const run = async (f: () => Promise<void>) => {
    setError(null);
    setWorking(true);
    try {
      await f();
    } catch (e) {
      setError(`${(e as Error).message ?? e}`);
    } finally {
      setWorking(false);
    }
  };
  const module = async () => Array.from(await build(effect));
  const install = () => run(async () => {
    const path = await invoke<string>("builder_module", { name: `${fileName(effect.name)}.osfx`, bytes: await module() });
    setPicked({ path, file: await invoke<FxFile>("fw_fx_inspect", { path }), from: "Effect Builder" });
  });
  const saveModule = () => run(async () => {
    const bytes = await module();
    const path = await save({ title: "Save Module", defaultPath: `${fileName(effect.name)}.osfx`, filters: [{ name: "Open Stomp effect module", extensions: ["osfx"] }] });
    if (path) await invoke("builder_save", { path, bytes });
  });
  const saveDrawing = () => run(async () => {
    const path = await save({ title: "Save Drawing", defaultPath: `${fileName(effect.name)}.osdraw`, filters: [{ name: "Effect Builder drawing", extensions: ["osdraw"] }] });
    if (path) await invoke("builder_save", { path, bytes: Array.from(new TextEncoder().encode(JSON.stringify(effect, null, 1))) });
  });
  const ready = !!state?.compiled && !state.problems.length && !working;
  const why = !connected ? "Connect a pedal first" : !modules ? "This pedal's firmware has no effect modules: update it first" : bluetooth ? "Installing a module needs the USB cable" : undefined;
  const all = [...(state?.problems ?? []), ...(state?.notes ?? [])];
  return (
    <div className="eb">
      <div className="eb-small">
        <strong>The Effect Builder needs a bigger screen.</strong>
        <span>Open the Manager on a computer to draw effects.</span>
        <button className="button" onClick={closeBuilder}>Back</button>
      </div>
      <header className="eb-top">
        <BackLink label="Back" onClick={() => (keepNow(), closeBuilder())} />
        <h2 className="sr-only">Effect Builder</h2>
        <input className="eb-name" value={effect.name} maxLength={23} aria-label="The effect's name" onChange={(e) => edit((x) => ({ ...x, name: e.target.value }), "name")} />
        <label className="eb-top-field">
          Block
          <select className="select" value={effect.kind} onChange={(e) => edit((x) => ({ ...x, kind: Number(e.target.value) as Kind, tails: Number(e.target.value) >= 2 }))}>
            {KINDS.map((k) => <option key={k.kind} value={k.kind}>{k.name}</option>)}
          </select>
        </label>
        <label className="eb-top-field" title="Turned off, it rings out instead of stopping. The pedal then adds the dry signal itself: wire only the wet sound to the Output.">
          <input type="checkbox" checked={effect.tails} onChange={(e) => edit((x) => ({ ...x, tails: e.target.checked }))} />
          Tails
        </label>
        <label className="eb-top-field">
          Author
          <input className="eb-author" value={effect.author} maxLength={15} placeholder="Your name" onChange={(e) => edit((x) => ({ ...x, author: e.target.value }), "author")} />
        </label>
        <span className="eb-gap" />
        <button className="icon-button" title="Undo (Ctrl+Z)" aria-label="Undo" disabled={!past} onClick={undo}><ArrowCounterClockwiseIcon size={17} /></button>
        <button className="icon-button" title="Redo (Ctrl+Shift+Z)" aria-label="Redo" disabled={!future} onClick={redo}><ArrowClockwiseIcon size={17} /></button>
        <button className="button" onClick={() => setOpening(true)}><FolderOpenIcon size={15} /> Effects…</button>
        <SaveMenu ready={ready} onModule={saveModule} onDrawing={saveDrawing} />
        <button className="button button-primary" disabled={!ready || !!why || busy} title={why} onClick={install}><TrayArrowDownIcon size={15} /> Install on Pedal…</button>
      </header>

      <div className="eb-work">
        <aside className="eb-side" aria-label="Boxes">
          <label className="eb-search">
            <MagnifyingGlassIcon size={14} aria-hidden />
            <input value={query} placeholder="Search boxes" aria-label="Search boxes" onChange={(e) => setQuery(e.target.value)} />
          </label>
          <div className="eb-side-list"><BoxList query={query} onAdd={addFromList} drag /></div>
        </aside>
        <Canvas problems={state?.problems ?? []} />
      </div>

      <footer className="eb-foot">
        <Listen />
        <span className="eb-gap" />
        <div className="eb-notes" role="status">
          {(error || unsaved || all.length > 0) && <WarningIcon size={15} weight="fill" aria-hidden className={error || state?.problems.length ? "is-bad" : ""} />}
          <span title={[error, ...all.map((p) => p.text)].filter(Boolean).join("\n")}>
            {error ?? (unsaved ? "There's no room left to keep this effect here: save its drawing to a file." : all[0]?.text)}
            {!error && all.length > 1 && ` (and ${all.length - 1} more)`}
          </span>
        </div>
        {state?.compiled && (
          <dl className="eb-stats">
            <div title="About how much of the pedal's processing it takes, in mono"><dt>DSP</dt><dd className={state.dsp > 40 ? "is-bad" : ""}>≈ {state.dsp < 10 ? state.dsp.toFixed(1) : Math.round(state.dsp)}%</dd></div>
            <div title="The pedal's effects share 4 MB"><dt>Memory</dt><dd>{sizeText(state.memory)}</dd></div>
            <div><dt>Knobs</dt><dd>{state.compiled.knobs.length} of 8</dd></div>
            <div><dt>Sound</dt><dd>{state.compiled.stereo ? "Stereo" : "Mono"}</dd></div>
          </dl>
        )}
      </footer>
      {opening && <Effects onClose={() => setOpening(false)} />}
      {picked && <InstallDialog {...picked} onClose={() => setPicked(null)} />}
    </div>
  );
}

function SaveMenu({ ready, onModule, onDrawing }: { ready: boolean; onModule: () => void; onDrawing: () => void }) {
  const [on, setOn] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!on) return;
    const away = (e: Event) => (e instanceof KeyboardEvent ? e.key === "Escape" : !box.current?.contains(e.target as Node)) && setOn(false);
    document.addEventListener("pointerdown", away);
    document.addEventListener("keydown", away);
    return () => {
      document.removeEventListener("pointerdown", away);
      document.removeEventListener("keydown", away);
    };
  }, [on]);
  const go = (f: () => void) => () => (setOn(false), f());
  return (
    <div className="eb-drop" ref={box}>
      <button className="button" aria-expanded={on} aria-haspopup="menu" onClick={() => setOn(!on)}>Save As <CaretDownIcon size={12} weight="bold" /></button>
      {on && (
        <div className="eb-drop-list" role="menu">
          <button role="menuitem" disabled={!ready} onClick={go(onModule)}><strong>Module…</strong><small>For the pedal: anyone can install it</small></button>
          <button role="menuitem" onClick={go(onDrawing)}><strong>Drawing…</strong><small>To open here again, or share and change</small></button>
        </div>
      )}
    </div>
  );
}

function Listen() {
  const s = useListen((x) => x), file = useRef<HTMLInputElement>(null);
  const choose = (v: Source) => (v === "file" && !s.file ? file.current?.click() : void play(v));
  const db = s.peak > 0 ? 20 * Math.log10(s.peak) : -99;
  return (
    <div className="eb-listen">
      <button className="button" onClick={() => (s.playing ? stop() : void play())}>
        {s.playing ? <><StopIcon size={14} weight="fill" /> Stop</> : <><PlayIcon size={14} weight="fill" /> Listen</>}
      </button>
      <select className="select" aria-label="What to play through it" value={s.source} onChange={(e) => choose(e.target.value as Source)}>
        <option value="guitar">Guitar</option>
        <option value="file">{s.file ?? "Audio File…"}</option>
        {/* (the desktop app has no permission for the microphone) */}
        {import.meta.env.VITE_WEB && <option value="input">Audio Input</option>}
      </select>
      {s.source === "file" && s.file && <button className="button button-small" onClick={() => file.current?.click()}>Change…</button>}
      <input ref={file} type="file" accept="audio/*" hidden onChange={(e) => {
        const f = e.target.files?.[0];
        e.target.value = "";
        if (f) void useFile(f);
      }} />
      <label className="eb-top-field" title="Off: hear what goes in"><input type="checkbox" checked={s.on} onChange={(e) => setOn(e.target.checked)} /> Effect On</label>
      <label className="eb-top-field">
        Volume
        <input type="range" min={0} max={1} step={0.01} value={s.volume} style={{ "--at": `${s.volume * 100}%` } as React.CSSProperties} onChange={(e) => setVolume(Number(e.target.value))} />
      </label>
      {s.playing && (
        <span className={`eb-meter ${s.peak > 1 ? "is-bad" : ""}`} title={s.peak > 1 ? "Too loud: it clips" : "How loud the effect is"}>
          <i style={{ width: `${Math.max(0, Math.min(100, ((db + 48) / 48) * 100))}%` }} />
        </span>
      )}
      {s.error && <span className="fw-error-text">{s.error}</span>}
    </div>
  );
}

/** The effects kept here, the examples, and opening a drawing from a file. */
function Effects({ onClose }: { onClose: () => void }) {
  const current = useBuilder((s) => s.effect.id);
  const [list, setList] = useState(savedEffects);
  const [error, setError] = useState<string | null>(null);
  const start = (f: () => void) => () => {
    try {
      f();
      onClose();
    } catch (e) {
      setError((e as Error).message);
    }
  };
  const file = async () => {
    const path = await open({ title: "Open Drawing", multiple: false, directory: false, filters: [{ name: "Effect Builder drawing", extensions: ["osdraw", "json"] }] });
    if (typeof path !== "string") return;
    try {
      const e = readEffect(await invoke<string>("builder_read", { path }));
      openEffect(e);
      keepNow();
      onClose();
    } catch (e) {
      setError(`${path.split(/[\\/]/).pop()}: ${(e as Error).message ?? e}.`);
    }
  };
  const remove = async (id: string, name: string) => {
    if (!(await ask({ title: "Delete Effect?", text: `"${name}" is deleted from this ${import.meta.env.VITE_WEB ? "browser" : "computer"}. A module made from it stays on the pedal.`, yes: "Delete", danger: true }))) return;
    forget(id);
    setList(savedEffects());
  };
  return (
    <Modal title="Effects" onClose={onClose} className="eb-effects">
      <div className="form">
        <div className="eb-effects-buttons">
          <button className="button button-primary" onClick={start(() => openEffect(emptyEffect()))}>New Effect</button>
          <button className="button" onClick={file}>Open Drawing…</button>
          <button className="button" title="Another effect like this one, with its own place on the pedal" onClick={start(() => copy())}>Duplicate This One</button>
        </div>
        {error && <Message tone="bad">{error}</Message>}
        <h3>Start from an Example</h3>
        <ul className="eb-examples">
          {EXAMPLES.map((x) => (
            <li key={x.name}><button onClick={start(() => openEffect(x.effect()))}><strong>{x.name}</strong><small>{x.about}</small></button></li>
          ))}
        </ul>
        <h3>My Effects</h3>
        {list.length ? (
          <ul className="eb-mine">
            {list.map((x) => (
              <li key={x.id}>
                <button onClick={start(() => openSaved(x.id))}><strong>{x.name || "No name"}</strong><small>{x.id === current ? "Open now" : new Date(x.time).toLocaleString([], { dateStyle: "medium", timeStyle: "short" })}</small></button>
                {x.id !== current && <button className="icon-button" title="Delete" aria-label={`Delete ${x.name}`} onClick={() => remove(x.id, x.name)}><TrashIcon size={15} /></button>}
              </li>
            ))}
          </ul>
        ) : (
          <p className="eb-none">Effects you change are kept here by themselves.</p>
        )}
      </div>
    </Modal>
  );
}
/** This effect again, as another one. */
function copy() {
  keepNow();
  const e = getBuilder().effect;
  openEffect({ ...e, id: newId(), name: `${e.name.slice(0, 21)} 2` });
  keepNow();
}
