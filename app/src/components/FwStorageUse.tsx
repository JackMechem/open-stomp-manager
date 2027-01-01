// How full the storage is that effects and shells share (firmware build 194; from build 195 models and IRs too), by type: for the top
// bar's readout, its popup and Storage › Manage.

import { useMemo } from "react";
import { useFw, type FwSlotAt } from "../fw";
import { slotTakes, taken } from "../fwManage";
import { kindBlock, kindName, MODULE_KINDS } from "../fwModules";
import { BLOCKS } from "../fwParams";

export interface UsePart {
  name: string;
  module?: string;
  count: number;
  bytes: number;
}

/** null: older firmware, or not read yet. */
export function useStorage() {
  const store = useFw((s) => s.fxStore);
  const modules = useFw((s) => s.modules);
  const shells = useFw((s) => s.shells);
  // build 195: the slots are in it too
  const room = useFw((s) => s.room);
  const namAt = useFw((s) => s.namAt);
  const irAt = useFw((s) => s.irAt);
  return useMemo(() => {
    if (store?.big == null || modules == null) return null;
    const installed = modules.filter((m) => m.where === "installed");
    const own = (shells?.list ?? []).filter((x) => !x.factory);
    const slots = (name: string, module: string, list: (FwSlotAt | null)[]): UsePart => {
      const of = list.filter((p) => p != null);
      return { name, module, count: of.length, bytes: of.reduce((n, p) => n + slotTakes(p), 0) };
    };
    const parts: UsePart[] = [
      ...(room ? [slots("Amp Models", "amp", namAt), slots("Cabinet IRs", "cab", irAt)] : []),
      ...MODULE_KINDS.map(({ kind }) => {
        const of = installed.filter((m) => m.kind === kind);
        return { name: kindName(kind), module: BLOCKS.find((b) => b.id === kindBlock(kind))?.module, count: of.length, bytes: of.reduce((n, m) => n + taken(m.size), 0) };
      }),
      { name: "Shells", count: own.length, bytes: own.reduce((n, x) => n + taken(x.size), 0) },
    ].filter((p) => p.count);
    const free = room ? room.free : (store.free ?? 0);
    const all = parts.reduce((n, p) => n + p.bytes, 0) + free;
    return all ? { parts, free, all, pct: ((all - free) / all) * 100, full: store.big === 0, everything: room != null } : null;
  }, [store, modules, shells, room, namAt, irAt]);
}

export const Bar = ({ parts, all }: { parts: UsePart[]; all: number }) => (
  <span className="dsp-bar" aria-hidden>
    {parts.map((p) => (
      <span key={p.name} data-module={p.module} className={p.module ? undefined : "storage-shells"} style={{ width: `${(p.bytes / all) * 100}%` }} />
    ))}
  </span>
);
