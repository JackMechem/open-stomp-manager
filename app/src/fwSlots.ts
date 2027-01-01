// Custom firmware: Model / Variant (v37). A slot named "Model | Variant" is one variant of Model; any
// other name is a model of its own, as is the USB upload. Models are listed in the order of their first slot,
// variants in slot order. Mirrors open-stomp-firmware main.c (pk_groups, pk_rows_in); presets still store the slot.

export const SEP = " | ";

/** In a preset, this number is the last USB upload: no model or IR has it. Firmware with 50 slots: 50. */
export const usbEntry = (slots: (string | null)[]) => Math.min(slots.length, 100);

/** From firmware build 199 on, as many as there is room for (the list is then longer than 100: fw_proto.rs parse_slots). */
export const noLimit = (slots: (string | null)[]) => slots.length > 100;

/** How many there are, in words. `what`: "model", "IR". */
export function usedText(slots: (string | null)[], what: string) {
  const n = slots.filter((x) => x != null).length;
  return noLimit(slots) ? `${n} ${what}${n === 1 ? "" : "s"}` : `${n} of ${slots.length} slots used`;
}

/** The first number free for a new one; null: all are used (fw_presets.rs free_slot). */
export function freeSlot(slots: (string | null)[]): number | null {
  const i = slots.findIndex((n, i) => !n && i !== 100);
  return i >= 0 ? i : noLimit(slots) ? slots.length : null;
}

export interface Variant {
  /** The slot's number (from 0), or `usbEntry` for the last USB upload. */
  entry: number;
  /** The USB upload. */
  usb?: boolean;
  /** The whole name. */
  name: string;
  /** The part after " | " (a plain name: all of it). */
  variant: string;
}

export interface Model {
  name: string;
  /** Named "Model | Variant" (a plain name or the USB upload: false, one variant). */
  grouped: boolean;
  variants: Variant[];
}

/** The model part's length: up to the first " | ", else all of it. */
const modelLen = (s: string) => {
  const i = s.indexOf(SEP);
  return i < 0 ? s.length : i;
};
export const modelPart = (s: string) => s.slice(0, modelLen(s));
export const variantPart = (s: string) => (s.includes(SEP) ? s.slice(modelLen(s) + SEP.length) : s);
export const isGrouped = (s: string) => s.includes(SEP);

/** The models among the slots (and the USB upload, when there is one, last). */
export function models(slots: (string | null)[], usb?: string | null): Model[] {
  const out: Model[] = [];
  const groups = new Map<string, Model>();
  slots.forEach((name, entry) => {
    if (!name) return;
    const v: Variant = { entry, name, variant: variantPart(name) };
    const grouped = isGrouped(name);
    const m = grouped ? groups.get(modelPart(name)) : undefined;
    if (m) {
      m.variants.push(v);
      return;
    }
    const own: Model = { name: grouped ? modelPart(name) : name, grouped, variants: [v] };
    if (grouped) groups.set(own.name, own);
    out.push(own);
  });
  if (usb) out.push({ name: `USB: ${usb}`, grouped: false, variants: [{ entry: usbEntry(slots), name: usb, variant: usb, usb: true }] });
  return out;
}

/** Where an entry is: [model, variant] indices, or null. */
export function locate(list: Model[], entry: number): [number, number] | null {
  for (let g = 0; g < list.length; g++) {
    const v = list[g].variants.findIndex((x) => x.entry === entry);
    if (v >= 0) return [g, v];
  }
  return null;
}

/**
 * The entry to select for model g, from the current entry: the variant with the same name if the new model has
 * it (the same mic on another cab), else the same position, else the first (pk_rows_in).
 */
export function switchModel(list: Model[], current: number | null, g: number): number {
  const target = list[g];
  const at = current == null ? null : locate(list, current);
  if (at && !list[at[0]].variants[at[1]].usb) {
    const cv = list[at[0]].variants[at[1]].variant;
    const same = target.variants.find((x) => isGrouped(x.name) && x.variant === cv);
    if (same) return same.entry;
  }
  const pos = at ? at[1] : 0;
  return target.variants[pos < target.variants.length ? pos : 0].entry;
}
