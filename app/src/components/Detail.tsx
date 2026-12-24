import { flashKey, send, useStore } from "../store";
import { MODULE_NAMES, titleCase } from "../text";
import type { Block, Param } from "../types";
import EqPanel, { EqViewPicker, eqBands, useEqView } from "./Eq";
import Knob from "./Knob";
import ModelPicker from "./ModelPicker";
import { useReveal } from "./useReveal";
import "./Detail.css";

function ParamControl({ block, param, editable }: { block: Block; param: Param; editable: boolean }) {
  const flash = useStore((s) => s.flashes[flashKey(block.module, param.slot)] ?? 0);
  const set = (value: number) => send({ type: "setParam", module: block.module, slot: param.slot, value });
  const label = titleCase(param.name);

  if (param.kind === "enum") {
    return (
      <div className="choice">
        <div className="choice-options" role="radiogroup" aria-label={label}>
          {flash > 0 && <span key={flash} className="flash" />}
          {param.options.map((o, i) => (
            <button
              key={o}
              role="radio"
              aria-checked={i === param.value}
              disabled={!editable}
              onClick={() => i !== param.value && set(i)}
            >
              {titleCase(o)}
            </button>
          ))}
        </div>
        <div className="control-label">{label}</div>
      </div>
    );
  }
  return (
    <Knob
      label={label}
      value={param.value}
      display={param.display}
      bipolar={param.kind === "bipolar"}
      disabled={!editable}
      flash={flash}
      onChange={set}
    />
  );
}

/** The selected block: its model, on/off and parameters. */
export default function Detail({ module }: { module: number }) {
  const block = useStore((s) => s.sections.live?.blocks[module]);
  const models = useStore((s) => s.sections.models?.[module]);
  const editable = useStore((s) => s.sections.conn?.canEditSound ?? false);
  const eqView = useEqView();
  const reveal = useReveal<HTMLElement>(module);
  if (!block) return null;

  // the EQ can also be drawn as a curve or faders, when its bands are known
  const isEq = block.key === "eq" && eqBands(block).length > 0;

  const name = MODULE_NAMES[block.key];
  const setHead = (model: number, on: boolean) => send({ type: "setHead", module: block.module, model, on });

  return (
    <section ref={reveal} className={`detail ${block.on ? "" : "detail-off"}`} aria-label={name} data-module={block.key}>
      <header className="detail-head">
        <div className="detail-title">
          <h2 className="detail-module">{name}</h2>
          {models && models.length > 1 ? (
            <ModelPicker name={`${name} model`} models={models} value={block.model} disabled={!editable} onPick={(m) => setHead(m, block.on)} />
          ) : (
            <span className="detail-model">{block.summary}</span>
          )}
        </div>
        <div className="detail-actions">
          {isEq && <EqViewPicker />}
          <button className="switch" role="switch" aria-label={name} aria-checked={block.on} disabled={!editable} onClick={() => setHead(block.model, !block.on)}>
            <span className="switch-track">
              <span className="switch-knob" />
            </span>
            {block.on ? "On" : "Off"}
          </button>
        </div>
      </header>
      {isEq && eqView !== "knobs" ? (
        <EqPanel
          key={block.model}
          block={block}
          view={eqView}
          editable={editable}
          renderParam={(p) => <ParamControl key={p.slot} block={block} param={p} editable={editable} />}
        />
      ) : block.params.length === 0 ? (
        <p className="detail-empty">This model has no settings.</p>
      ) : (
        <div className="params">
          {block.params.map((p) => (
            <ParamControl key={p.slot} block={block} param={p} editable={editable} />
          ))}
        </div>
      )}
    </section>
  );
}
