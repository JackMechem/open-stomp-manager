// Custom firmware: controls for its parameters and settings, in the firmware's own units. Built on the
// app's Knob, choice buttons, picker and switch, so they look like the rest of the app.

import { CaretDownIcon } from "@phosphor-icons/react";
import { useEffect, useId, useRef, useState } from "react";
import { sentRecently } from "../fw";
import { formatValue, fromPosition, positions, resetValue, SETTING_HINTS, toPosition, type FwParam } from "../fwParams";
import Knob from "./Knob";
import Slider from "./Slider";
import "./Detail.css";
import "./ModelPicker.css";

/** A counter bumped when `value` changes other than by this app (a knob turned on the pedal). */
export function useChangeFlash(key: string, value: number | null) {
  const last = useRef(value);
  const [flash, setFlash] = useState(0);
  useEffect(() => {
    if (last.current != null && value != null && value !== last.current && !sentRecently(key)) setFlash((f) => f + 1);
    last.current = value;
  }, [key, value]);
  return flash;
}

interface ControlProps {
  param: FwParam;
  value: number | null;
  disabled: boolean;
  onChange: (value: number) => void;
}

export function FwKnob({ param, value, disabled, onChange }: ControlProps) {
  const flash = useChangeFlash(param.key, value);
  const n = positions(param);
  const home = resetValue(param);
  // a gain that can cut and boost draws its arc from 0 dB (as an EQ band's from the centre)
  const gain = (param.fmt === "db" || param.unit === "dB") && param.lo < 0 && param.hi > 0 && param.lo !== -param.hi;
  return (
    <Knob
      label={param.label}
      value={value == null ? 0 : toPosition(param, value)}
      max={n}
      format={(pos) => formatValue(param, fromPosition(param, pos))}
      home={home == null ? undefined : toPosition(param, home)}
      display={value == null ? "—" : formatValue(param, value)}
      bipolar={param.lo === -param.hi}
      zero={gain ? toPosition(param, 0) : undefined}
      disabled={disabled || value == null}
      flash={flash}
      onChange={(pos) => onChange(fromPosition(param, pos))}
    />
  );
}

/** A short list as buttons (Mode, Speed, Tap note). */
export function FwChoice({ param, value, disabled, onChange }: ControlProps) {
  const flash = useChangeFlash(param.key, value);
  const v = value == null ? null : Math.round(value);
  return (
    <div className="choice">
      <div className="choice-options" role="radiogroup" aria-label={param.label}>
        {flash > 0 && <span key={flash} className="flash" />}
        {(param.labels ?? []).map((l, i) => (
          <button key={l} role="radio" aria-checked={param.lo + i === v} disabled={disabled || v == null} onClick={() => param.lo + i !== v && onChange(param.lo + i)}>
            {l}
          </button>
        ))}
      </div>
      <div className="control-label">{param.label}</div>
    </div>
  );
}

/** A parameter as the control that suits it. */
export function FwControl(props: ControlProps) {
  if (props.param.fmt === "list" && (props.param.labels?.length ?? 0) <= 5) return <FwChoice {...props} />;
  return <FwKnob {...props} />;
}

export interface PickItem {
  value: number;
  label: string;
  /** Shown before the label (a slot number). */
  number?: string;
  disabled?: boolean;
}

/** A name that opens a list to pick from (a block's type, a model or IR slot, an EQ preset). */
export function FwPicker({
  items,
  value,
  text,
  disabled,
  small,
  onPick,
}: {
  items: PickItem[];
  value: number | null;
  /** What the button shows (else the selected item's label). */
  text?: string;
  disabled: boolean;
  small?: boolean;
  onPick: (value: number) => void;
}) {
  const [open, setOpen] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  const selected = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    if (!open) return;
    selected.current?.scrollIntoView({ block: "center" });
    const close = (e: MouseEvent) => !root.current?.contains(e.target as Node) && setOpen(false);
    const esc = (e: KeyboardEvent) => e.key === "Escape" && setOpen(false);
    document.addEventListener("mousedown", close);
    document.addEventListener("keydown", esc);
    return () => {
      document.removeEventListener("mousedown", close);
      document.removeEventListener("keydown", esc);
    };
  }, [open]);
  const current = items.find((i) => i.value === value);
  return (
    <div className={`picker ${small ? "fw-picker-small" : ""}`} ref={root}>
      <button className="picker-button" disabled={disabled} onClick={() => setOpen(!open)}>
        {text ?? current?.label ?? "—"}
        {!disabled && <CaretDownIcon size={small ? 12 : 14} weight="bold" />}
      </button>
      {open && (
        <ul className="picker-list" role="listbox">
          {items.map((it) => (
            <li key={it.value}>
              <button
                ref={it.value === value ? selected : undefined}
                role="option"
                aria-selected={it.value === value}
                className={it.value === value ? "picker-on" : ""}
                disabled={it.disabled}
                onClick={() => {
                  setOpen(false);
                  if (it.value !== value) onPick(it.value);
                }}
              >
                {it.number != null && <span className="picker-number">{it.number}</span>}
                {it.label}
              </button>
            </li>
          ))}
          {items.length === 0 && <li className="fw-picker-empty">Nothing saved yet</li>}
        </ul>
      )}
    </div>
  );
}

export function FwSwitch({
  id,
  label,
  describedBy,
  on,
  disabled,
  onChange,
}: {
  id?: string;
  label?: string;
  describedBy?: string;
  on: boolean | null;
  disabled: boolean;
  onChange: (on: boolean) => void;
}) {
  return (
    <button
      id={id}
      className="switch"
      role="switch"
      aria-checked={on ?? false}
      aria-label={label}
      aria-describedby={describedBy}
      disabled={disabled || on == null}
      onClick={() => onChange(!on)}
    >
      <span className="switch-track">
        <span className="switch-knob" />
      </span>
      {label}
    </button>
  );
}

/** A setting on one line: its label, then a switch or a list; numbers as the app's slider. */
export function FwSettingRow({
  param,
  value,
  labels,
  unsaved,
  disabled,
  onChange,
}: ControlProps & { labels?: readonly string[]; unsaved?: boolean }) {
  const list = labels ?? param.labels;
  const id = useId();
  if (param.fmt !== "onoff" && param.fmt !== "list") {
    return (
      <Slider
        label={param.label}
        value={value == null ? null : toPosition(param, value)}
        max={positions(param)}
        centred={param.lo === -param.hi}
        format={(pos) => formatValue(param, fromPosition(param, pos))}
        disabled={disabled}
        onChange={(pos) => onChange(fromPosition(param, pos))}
      />
    );
  }
  const hint = SETTING_HINTS[param.key];
  return (
    <div className="setting">
      <div className="setting-text">
        {/* a label: clicking the name works the switch or opens the list */}
        <label className="setting-label" htmlFor={id}>
          {param.label}
          {unsaved && <span className="fw-unsaved" title="Not yet written to the pedal's flash (it saves a second after the last change)" />}
        </label>
        {hint && (
          <span className="setting-description" id={`${id}-d`}>
            {hint}
          </span>
        )}
      </div>
      {param.fmt === "onoff" ? (
        <FwSwitch id={id} describedBy={hint ? `${id}-d` : undefined} on={value == null ? null : value > 0.5} disabled={disabled} onChange={(on) => onChange(on ? 1 : 0)} />
      ) : (
        <select
          id={id}
          className="select"
          aria-describedby={hint ? `${id}-d` : undefined}
          value={value == null ? "" : Math.round(value)}
          disabled={disabled || value == null}
          onChange={(e) => onChange(Number(e.target.value))}
        >
          {value == null && <option value="">—</option>}
          {(list ?? []).map((l, i) => (
            <option key={i} value={param.lo + i}>
              {l}
            </option>
          ))}
        </select>
      )}
    </div>
  );
}
