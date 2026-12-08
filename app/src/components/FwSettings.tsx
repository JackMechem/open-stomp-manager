// Custom firmware (private): the pedal's own settings (Settings on its screen), grouped as it groups them, with
// the Global EQ (curve and presets), the custom theme's colours and Reset all settings. They apply at once and
// the pedal writes them to flash a second after the last change.

import { ArrowCounterClockwiseIcon, CopyIcon } from "@phosphor-icons/react";
import { useEffect, useRef, useState } from "react";
import { fwJob, fwSet, setFwUi, useFw, useFwUi } from "../fw";
import { GEQ_PRESETS, SETTING_DEFAULTS, SETTINGS_GROUPS, THEME_ROLES, type FwSetting } from "../fwParams";
import { FwSettingRow } from "./FwControls";
import FwEq from "./FwEq";
import { EqPresetPicker } from "./FwSound";
import { InfoRows } from "./FwStatusPage";
import "./Settings.css";

function Row({ s }: { s: FwSetting }) {
  const settings = useFw((st) => st.settings);
  const unsaved = useFw((st) => st.unsaved);
  const themes = useFw((st) => st.themes);
  const busy = useFw((st) => st.busy != null);
  const has = s.key in settings;
  return (
    <FwSettingRow
      param={s}
      value={has ? settings[s.key] : null}
      labels={s.themes ? themes : undefined}
      unsaved={unsaved.includes(s.key)}
      disabled={busy || !has}
      onChange={(v) => fwSet(s.key, v)}
    />
  );
}

function GlobalEq({ settings }: { settings: FwSetting[] }) {
  const values = useFw((s) => s.settings);
  const busy = useFw((s) => s.busy != null);
  const [toggle, ...params] = settings;
  const vals = params.map((p) => (p.key in values ? values[p.key] : null));
  return (
    <>
      <Row s={toggle} />
      <div className="fw-geq-head">
        <span className="setting-label">Curve</span>
        <EqPresetPicker type={0} params={params} values={vals} disabled={busy} list={GEQ_PRESETS} />
      </div>
      <FwEq type={0} params={params} values={vals} editable={!busy} onSet={(k, v) => fwSet(k, v)} />
      {params.map((p) => (
        <Row key={p.key} s={p} />
      ))}
    </>
  );
}

/** The custom theme's colours. Changing one switches the pedal to Custom, starting from the theme in use. */
function ThemeColours() {
  const tc = useFw((s) => s.themeColors);
  const busy = useFw((s) => s.busy != null);
  const colours = new Map(tc?.colors ?? []);
  // a colour input fires on every movement: send the last one a moment after it settles
  const timers = useRef(new Map<string, ReturnType<typeof setTimeout>>());
  const [local, setLocal] = useState<Record<string, string>>({});
  useEffect(() => setLocal({}), [tc]);
  const send = (role: string, hex: string) => {
    setLocal((l) => ({ ...l, [role]: hex }));
    clearTimeout(timers.current.get(role));
    timers.current.set(
      role,
      setTimeout(() => fwJob({ type: "themeColor", role, color: hex.replace("#", "").toUpperCase() }), 150),
    );
  };
  return (
    <section className="settings-group">
      <div className="settings-group-head">
        <h3>Theme Colours</h3>
        <p>
          The pedal's screen colours ({tc ? `now: ${tc.name}` : "reading…"}). Changing one makes a Custom theme from the one in use. A block left on
          “Default” keeps its usual colour.
        </p>
      </div>
      <div className="fw-colours">
        {THEME_ROLES.map(({ role, label }, i) => {
          const c = local[role] ?? (colours.get(role) ? `#${colours.get(role)}` : null);
          const block = i >= 8;
          return (
            <label key={role} className="fw-colour">
              <input type="color" value={c ?? "#000000"} disabled={busy || !tc} onChange={(e) => send(role, e.target.value)} />
              <span className="fw-colour-label">{label}</span>
              <span className="fw-colour-value">{c ? c.toUpperCase() : block ? "Default" : "—"}</span>
              {block && c && (
                <button
                  className="button button-small button-quiet"
                  title="Back to the block's usual colour"
                  disabled={busy}
                  onClick={(e) => {
                    e.preventDefault();
                    fwJob({ type: "themeColor", role, color: "000000" });
                  }}
                >
                  Default
                </button>
              )}
            </label>
          );
        })}
      </div>
      <div className="settings-buttons">
        <button className="button button-small" disabled={busy || !tc} title="Make the theme in use the Custom theme, to edit it" onClick={() => fwJob({ type: "themeCopy" })}>
          <CopyIcon size={14} /> Copy the Theme in Use to Custom
        </button>
      </div>
    </section>
  );
}

function Reset() {
  const settings = useFw((s) => s.settings);
  const busy = useFw((s) => s.busy != null);
  const keys = Object.keys(SETTING_DEFAULTS).filter((k) => k in settings);
  const changed = keys.filter((k) => Math.abs(settings[k] - SETTING_DEFAULTS[k]) > 0.002 + 1e-5 * Math.abs(SETTING_DEFAULTS[k]));
  return (
    <section className="settings-group">
      <div className="settings-group-head">
        <h3>Reset All Settings</h3>
        <p>Puts every setting here back to how the firmware starts (presets, models and IRs stay). {changed.length ? `${changed.length} differ now.` : "All are at their defaults."}</p>
      </div>
      <div className="settings-buttons">
        <button
          className="button"
          disabled={busy || changed.length === 0}
          onClick={() => {
            if (!window.confirm(`Reset ${changed.length} setting${changed.length === 1 ? "" : "s"} to the defaults? This includes the theme and its custom colours.`)) return;
            for (const k of changed) fwSet(k, SETTING_DEFAULTS[k]);
          }}
        >
          <ArrowCounterClockwiseIcon size={15} /> Reset All Settings
        </button>
      </div>
    </section>
  );
}

export default function FwSettings() {
  const group = useFwUi((s) => s.group);
  const known = useFw((s) => Object.keys(s.settings).length > 0);
  const unsaved = useFw((s) => s.unsaved.length);
  const g = SETTINGS_GROUPS[group] ?? SETTINGS_GROUPS[0];
  return (
    <div className="fw-page fw-settings">
      <nav className="fw-groups" aria-label="Settings groups">
        {SETTINGS_GROUPS.map((x, i) => (
          <button key={x.title} className="fw-group" aria-current={i === group || undefined} onClick={() => setFwUi({ group: i })}>
            {x.title}
          </button>
        ))}
        <button className="fw-group" aria-current={group === SETTINGS_GROUPS.length || undefined} onClick={() => setFwUi({ group: SETTINGS_GROUPS.length })}>
          Theme Colours
        </button>
      </nav>
      <div className="fw-group-body">
        {!known && <p className="fw-note">Reading the pedal's settings…</p>}
        {unsaved > 0 && <p className="fw-note">Writing to the pedal's flash a second after the last change…</p>}
        {group === SETTINGS_GROUPS.length ? (
          <ThemeColours />
        ) : g.page === "info" ? (
          <section className="settings-group">
            <div className="settings-group-head">
              <h3>Info</h3>
            </div>
            <InfoRows />
          </section>
        ) : g.page === "reset" ? (
          <Reset />
        ) : (
          <section className="settings-group">
            <div className="settings-group-head">
              <h3>{g.title}</h3>
              {g.page === "geq" && <p>An EQ on the output, after every preset (also on the pedal's EQ button).</p>}
            </div>
            {g.page === "geq" ? <GlobalEq settings={g.settings} /> : g.settings.map((s) => <Row key={s.key} s={s} />)}
          </section>
        )}
      </div>
    </div>
  );
}
