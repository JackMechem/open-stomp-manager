// Settings → Appearance → Customise: colour pickers for the theme's tokens and a CSS editor. Both edit
// the same CSS (prefs.ts `cssText`): a picker writes its variable into the `:root { }` block, and the
// editor shows and changes all of it. It applies as it changes.

import { ArrowCounterClockwiseIcon } from "@phosphor-icons/react";
import { invoke } from "@tauri-apps/api/core";
import { save } from "@tauri-apps/plugin-dialog";
import { useState } from "react";
import { cssVar, setCssText, usePrefs, withCssVar } from "../prefs";
import { Message } from "./Modal";
import "./ThemeEditor.css";

const GROUPS: { title: string; vars: [string, string][] }[] = [
  {
    title: "Backgrounds",
    vars: [
      ["--bg", "Window"],
      ["--surface", "Panels and Dialogs"],
      ["--raised", "Buttons and Fields"],
      ["--hover", "Under the Pointer"],
      ["--line", "Borders"],
    ],
  },
  {
    title: "Text",
    vars: [
      ["--text", "Main Text"],
      ["--text-2", "Labels"],
      ["--text-3", "Hints"],
    ],
  },
  {
    title: "Accent",
    vars: [
      ["--accent", "Accent"],
      ["--accent-text", "Text on the Accent"],
      ["--danger", "Errors"],
      ["--success", "Success"],
    ],
  },
  {
    title: "Effect Blocks",
    vars: [
      ["--mod-gate", "Gate"],
      ["--mod-odfx", "OD/FX"],
      ["--mod-amp", "Amp"],
      ["--mod-cab", "Cab"],
      ["--mod-eq", "EQ"],
      ["--mod-mod", "Mod"],
      ["--mod-delay", "Delay"],
      ["--mod-reverb", "Reverb"],
      ["--mod-wah", "Wah"],
      ["--mod-split", "Split"],
      ["--mod-loop", "Looper"],
      ["--mod-drum", "Drums"],
    ],
  },
];

/** Any CSS colour as #rrggbb, for the colour input (which takes nothing else). */
function toHex(colour: string) {
  const ctx = document.createElement("canvas").getContext("2d");
  if (!ctx) return "#000000";
  ctx.fillStyle = "#000000";
  ctx.fillStyle = colour;
  return ctx.fillStyle.startsWith("#") ? ctx.fillStyle : "#000000";
}

function ColourRow({ name, label, css }: { name: string; label: string; css: string }) {
  const own = cssVar(css, name);
  // what the window shows now: this CSS, else the custom file or the theme
  const shown = own ?? getComputedStyle(document.documentElement).getPropertyValue(name).trim();
  const [draft, setDraft] = useState<string | null>(null);
  const apply = (v: string) => setCssText(withCssVar(css, name, v));
  const commit = () => {
    if (draft != null && CSS.supports("color", draft.trim())) apply(draft.trim());
    setDraft(null);
  };
  return (
    <div className={`colour ${own ? "colour-own" : ""}`}>
      <input type="color" aria-label={label} value={toHex(shown)} onChange={(e) => apply(e.target.value)} />
      <span className="colour-label">{label}</span>
      <input
        className="colour-value"
        aria-label={`${label} value`}
        spellCheck={false}
        value={draft ?? shown}
        onChange={(e) => setDraft(e.target.value)}
        onBlur={commit}
        onKeyDown={(e) => {
          if (e.key === "Enter") commit();
          if (e.key === "Escape") {
            e.stopPropagation();
            setDraft(null);
          }
        }}
      />
      <button className="icon-button colour-reset" title="Back to the theme's colour" aria-label={`Reset ${label}`} disabled={!own} onClick={() => setCssText(withCssVar(css, name, null))}>
        <ArrowCounterClockwiseIcon size={14} />
      </button>
    </div>
  );
}

function Colours({ css }: { css: string }) {
  // re-read the theme's colours when it changes
  usePrefs((s) => s.theme);
  return (
    <div className="colour-groups">
      {GROUPS.map((g) => (
        <div key={g.title} className="colour-group">
          <h4>{g.title}</h4>
          {g.vars.map(([name, label]) => (
            <ColourRow key={name} name={name} label={label} css={css} />
          ))}
        </div>
      ))}
    </div>
  );
}

const PLACEHOLDER = `/* Your own CSS, applied as you type. For example: */
:root {
  --accent: #e0457b;
}

.current-name {
  font-size: 44px;
}`;

function CssEditor({ css }: { css: string }) {
  return (
    <textarea
      className="css-editor"
      aria-label="Custom CSS"
      spellCheck={false}
      autoCapitalize="off"
      autoCorrect="off"
      placeholder={PLACEHOLDER}
      value={css}
      onChange={(e) => setCssText(e.target.value)}
      onKeyDown={(e) => {
        // Tab indents instead of leaving the editor (Escape then Tab still leaves)
        if (e.key !== "Tab" || e.shiftKey) return;
        e.preventDefault();
        const el = e.currentTarget;
        const { selectionStart: a, selectionEnd: b } = el;
        setCssText(css.slice(0, a) + "  " + css.slice(b));
        requestAnimationFrame(() => el.setSelectionRange(a + 2, a + 2));
      }}
    />
  );
}

export default function ThemeEditor() {
  const css = usePrefs((s) => s.cssText);
  const [tab, setTab] = useState<"colours" | "css">("colours");
  const [confirmReset, setConfirmReset] = useState(false);
  const [result, setResult] = useState<{ error: boolean; text: string } | null>(null);

  const saveFile = async () => {
    const path = await save({ title: "Save Theme", defaultPath: "my-theme.css", filters: [{ name: "CSS", extensions: ["css"] }] });
    if (!path) return;
    try {
      await invoke("write_theme", { path, text: css });
      setResult({ error: false, text: `Saved ${path.split(/[\\/]/).pop()}.` });
    } catch (e) {
      setResult({ error: true, text: String(e) });
    }
  };

  return (
    <>
      <div className="editor-tabs" role="group" aria-label="Customise with">
        <button aria-pressed={tab === "colours"} onClick={() => setTab("colours")}>
          Colours
        </button>
        <button aria-pressed={tab === "css"} onClick={() => setTab("css")}>
          CSS
        </button>
      </div>
      {tab === "colours" ? <Colours css={css} /> : <CssEditor css={css} />}
      {confirmReset ? (
        <div className="settings-buttons">
          <span className="reset-question">Remove all your colours and CSS?</span>
          <button
            className="button button-small button-primary"
            onClick={() => {
              setCssText("");
              setConfirmReset(false);
            }}
          >
            Remove
          </button>
          <button className="button button-small button-quiet" onClick={() => setConfirmReset(false)}>
            Cancel
          </button>
        </div>
      ) : (
        <div className="settings-buttons">
          <button className="button button-small" disabled={!css.trim()} onClick={saveFile}>
            Save as File…
          </button>
          <button className="button button-small button-quiet" disabled={!css.trim()} onClick={() => setConfirmReset(true)}>
            <ArrowCounterClockwiseIcon size={14} /> Reset All
          </button>
        </div>
      )}
      {result && <Message tone={result.error ? "bad" : "good"}>{result.text}</Message>}
    </>
  );
}
