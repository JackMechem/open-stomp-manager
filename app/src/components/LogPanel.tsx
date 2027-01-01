import { ArrowLineDownIcon, BracketsCurlyIcon, CopyIcon, FloppyDiskIcon, FlagIcon, FunnelIcon, HandTapIcon, InfoIcon, MagnifyingGlassIcon, PulseIcon, RecordIcon, StopIcon, TrashIcon, WarningIcon, XIcon } from "@phosphor-icons/react";
import { invoke } from "@tauri-apps/api/core";
import { save } from "@tauri-apps/plugin-dialog";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { useFw } from "../fw";
import { send, useStore } from "../store";
import type { LogFilter, LogRow, LogTopic } from "../types";
import { targetLabels } from "./FwSettings";
import { setShowLog } from "../ui";
import "./LogPanel.css";

const OVERSCAN = 20;

const DEFAULT_FILTER: LogFilter = {
  presets: true,
  effects: true,
  looper: true,
  drum: true,
  tuner: true,
  device: true,
  sysex: false,
  verbose: false,
  pedal: true,
  host: true,
  topics: ["problems", "presets", "effects", "looper", "tuner", "system", "power", "usb", "bluetooth"],
  search: "",
};

/** A pedal on Open Stomp (fw_log.rs). */
const TOPICS: { key: LogTopic; label: string; title?: string }[] = [
  { key: "problems", label: "Problems", title: "Dropouts, crashes, errors, and what couldn't be done" },
  { key: "presets", label: "Presets", title: "Presets and scenes" },
  { key: "effects", label: "Sound", title: "Blocks, their controls, models and IRs" },
  { key: "looper", label: "Looper", title: "The looper, drums and tempo" },
  { key: "tuner", label: "Tuner" },
  { key: "system", label: "System", title: "Connecting, the pedal's messages and screens, settings" },
  { key: "power", label: "Power", title: "Battery and charging" },
  { key: "usb", label: "USB" },
  { key: "bluetooth", label: "Bluetooth" },
  { key: "readings", label: "Readings", title: "Once a second: DSP load, levels, timings, battery voltage" },
  { key: "commands", label: "Commands", title: "Every command to the pedal and its reply" },
];

const CHIPS: { key: keyof Omit<LogFilter, "search" | "topics">; label: string; title?: string }[] = [
  { key: "presets", label: "Presets" },
  { key: "effects", label: "Effects" },
  { key: "looper", label: "Looper" },
  { key: "drum", label: "Drums" },
  { key: "tuner", label: "Tuner" },
  { key: "device", label: "Device" },
  { key: "sysex", label: "SysEx", title: "Request/reply plumbing: sync reads, acks, uploads" },
  { key: "verbose", label: "Redundant", title: "Values the pedal re-sends after a preset change that were already known" },
  { key: "pedal", label: "From Pedal" },
  { key: "host", label: "From App" },
];

/** The pedal's keys by the names its pages have. */
let labels: Map<string, string> | null = null;
const subjectOf = (row: LogRow) => (row.openStomp && row.category === "effects" ? ((labels ??= targetLabels()).get(row.subject) ?? row.subject) : row.subject);

function Row({ row, fresh, raw }: { row: LogRow; fresh: boolean; raw: boolean }) {
  const cls = `row row-${row.kind} ${fresh ? "row-new" : ""}`;
  if (row.kind === "mark") {
    return (
      <div className={cls}>
        <span className="row-time">{row.time}</span>
        <span className="row-mark">
          <FlagIcon size={13} weight="fill" /> {row.subject}
        </span>
      </div>
    );
  }
  if (row.kind !== "event") {
    return (
      <div className={cls}>
        <span className="row-time">{row.time}</span>
        <span className="row-note">
          {row.kind === "error" ? <WarningIcon size={13} /> : <InfoIcon size={13} />} {row.subject}
        </span>
      </div>
    );
  }
  const title = [row.from != null ? `${row.from} → ${row.value} (${row.count} updates)` : row.value, row.raw.slice(0, 290)].join("\n");
  if (row.openStomp) {
    // (two lines: what it says needs the panel's whole width)
    return (
      <div className={`${cls} row-two`} data-problem={row.category === "problems" || undefined} title={title}>
        <span className="row-top">
          <span>{row.time.slice(0, -4)}</span>
          <span className="row-category">{row.categoryTitle}</span>
          {row.origin === "host" && <span>From the app</span>}
          {row.count > 1 && <span>{row.count} changes</span>}
        </span>
        <span className="row-says">
          <span className="row-what">{subjectOf(row)}</span>
          {row.from != null && <span className="row-from">{row.from} →</span>}
          {row.value && <b>{row.value}</b>}
        </span>
        {raw && row.raw && <span className="row-raw">{row.raw.slice(0, 600)}</span>}
      </div>
    );
  }
  return (
    <div className={`${cls} ${raw ? "row-with-raw" : ""}`} data-category={row.category} title={title}>
      <span className="row-time">{row.time}</span>
      <span className={`row-origin row-origin-${row.origin}`}>{row.origin === "pedal" ? "Pedal" : "App"}</span>
      <span className="row-category">{row.categoryTitle}</span>
      <span className={`row-subject ${row.plumbing ? "row-plumbing" : ""}`}>{row.subject}</span>
      {row.from != null && <span className="row-from">{row.from} →</span>}
      <span className="row-value">{row.value}</span>
      {row.count > 1 && <span className="row-count">×{row.count}</span>}
      {raw && row.raw && <span className="row-raw">{row.raw.slice(0, 600)}</span>}
    </div>
  );
}

export default function LogPanel() {
  const summary = useStore((s) => s.sections.log);
  const [filter, setFilter] = useState(DEFAULT_FILTER);
  const [raw, setRaw] = useState(false);
  const [follow, setFollow] = useState(true);
  const [view, setView] = useState<{ start: number; rows: LogRow[]; fresh: Set<number> }>({ start: 0, rows: [], fresh: new Set() });
  const [range, setRange] = useState({ top: 0, height: 0 });
  const scroller = useRef<HTMLDivElement>(null);
  const maxSeen = useRef(-1);
  const request = useRef(0);
  const fwOn = useFw((s) => s.connected);
  // (a pedal that was unplugged: its rows are still there)
  const [openStomp, setOpenStomp] = useState(fwOn);
  const midiOn = useStore((s) => s.sections.conn?.status.kind === "connected");
  useEffect(() => {
    if (fwOn) setOpenStomp(true);
    else if (midiOn) setOpenStomp(false);
  }, [fwOn, midiOn]);
  const [recording, setRecording] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  useEffect(() => void invoke<boolean>("log_recording").then(setRecording, () => {}), [summary?.total]);
  const rowH = openStomp ? (raw ? 62 : 44) : raw ? 46 : 30;
  const count = summary?.count ?? 0;

  // the search waits for a pause in typing; the chips apply at once
  useEffect(() => {
    const t = setTimeout(() => send({ type: "setLogFilter", filter }), filter.search ? 150 : 0);
    return () => clearTimeout(t);
  }, [filter]);

  // fetch the rows on screen whenever the log, the filter or the scroll position changes
  const first = Math.max(0, Math.floor(range.top / rowH) - OVERSCAN);
  const last = Math.min(count, Math.ceil((range.top + range.height) / rowH) + OVERSCAN);
  useEffect(() => {
    const id = ++request.current;
    invoke<LogRow[]>("log_rows", { start: first, count: last - first }).then((rows) => {
      if (id !== request.current) return;
      const fresh = new Set(rows.filter((r) => r.id > maxSeen.current && maxSeen.current >= 0).map((r) => r.id));
      maxSeen.current = Math.max(maxSeen.current, ...rows.map((r) => r.id), 0);
      setView({ start: first, rows, fresh });
    });
  }, [summary?.generation, count, first, last]);

  // stay at the bottom while following
  useLayoutEffect(() => {
    const el = scroller.current;
    if (el && follow) el.scrollTop = el.scrollHeight;
  }, [count, follow, rowH]);

  useEffect(() => {
    const el = scroller.current;
    if (!el) return;
    const measure = () => setRange({ top: el.scrollTop, height: el.clientHeight });
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    measure();
    return () => ro.disconnect();
  }, []);

  const onScroll = () => {
    const el = scroller.current!;
    setRange({ top: el.scrollTop, height: el.clientHeight });
    const atBottom = el.scrollHeight - el.scrollTop - el.clientHeight < rowH;
    if (atBottom !== follow) setFollow(atBottom);
  };

  const copy = async () => {
    const text = await invoke<string>("log_export");
    try {
      await navigator.clipboard.writeText(text);
    } catch {
      // older WebKitGTK: the clipboard API needs a fallback
      const ta = document.createElement("textarea");
      ta.value = text;
      document.body.appendChild(ta);
      ta.select();
      document.execCommand("copy");
      ta.remove();
    }
  };

  const stamp = () => new Date().toLocaleString("sv").replace(/[: ]/g, "-");
  const pickFile = (title: string, name: string) => save({ title, defaultPath: `${name} ${stamp()}.txt`, filters: [{ name: "Text", extensions: ["txt"] }] });
  const saveLog = async () => {
    const path = await pickFile("Save Log", "Open Stomp log");
    if (path) await invoke("log_save", { path }).then(() => setProblem(null), (e) => setProblem(String(e)));
  };
  const record = async () => {
    const path = recording ? null : await pickFile("Record to File", "Open Stomp recording");
    if (!recording && !path) return;
    await invoke("log_record", { path }).then(
      () => {
        setRecording(!recording);
        setProblem(null);
      },
      (e) => setProblem(String(e)),
    );
  };
  const topic = (t: LogTopic) => setFilter({ ...filter, topics: filter.topics.includes(t) ? filter.topics.filter((x) => x !== t) : [...filter.topics, t] });

  return (
    <aside className="log" aria-label="Activity Log" tabIndex={-1}>
      <header className="log-head">
        <PulseIcon size={15} />
        <span className="log-title">Activity Log</span>
        <span className="log-count">{count}</span>
        <span className="log-tools">
          <button className={follow ? "on" : ""} aria-pressed={follow} title="Follow new events" onClick={() => setFollow(!follow)}>
            <ArrowLineDownIcon size={15} />
          </button>
          <button className={raw ? "on" : ""} aria-pressed={raw} title={openStomp ? "Show the pedal's own text" : "Show raw MIDI bytes"} onClick={() => setRaw(!raw)}>
            <BracketsCurlyIcon size={15} />
          </button>
          <button title="Copy the visible log as text" onClick={copy}>
            <CopyIcon size={15} />
          </button>
          <button title="Save the whole log to a file" onClick={() => void saveLog()}>
            <FloppyDiskIcon size={15} />
          </button>
          {openStomp && (
            <button
              className={recording ? "on" : ""}
              aria-pressed={recording}
              title={recording ? "Stop recording" : "Record to File: everything the pedal says, every status line too (up to about 60 MB an hour)"}
              onClick={() => void record()}
            >
              {recording ? <StopIcon size={15} weight="fill" /> : <RecordIcon size={15} />}
            </button>
          )}
          <button title="Clear the log" onClick={() => send({ type: "clearLog" })}>
            <TrashIcon size={15} />
          </button>
          <button title="Hide the activity log (Ctrl+L)" onClick={() => setShowLog(false)}>
            <XIcon size={15} />
          </button>
        </span>
      </header>
      <div className="log-chips">
        {openStomp &&
          TOPICS.map((c) => (
            <button key={c.key} className="log-chip" aria-pressed={filter.topics.includes(c.key)} title={c.title} onClick={() => topic(c.key)}>
              {c.label}
            </button>
          ))}
        {(openStomp ? [] : CHIPS).map((c) => (
          <button
            key={c.key}
            className="log-chip"
            aria-pressed={filter[c.key]}
            title={c.title}
            onClick={() => setFilter({ ...filter, [c.key]: !filter[c.key] })}
          >
            {c.label}
          </button>
        ))}
      </div>
      {recording && <p className="log-said">Recording to a file. Stop it with the red button.</p>}
      {problem && (
        <p className="log-said log-bad" role="alert">
          {problem}
        </p>
      )}
      <label className="log-search">
        <MagnifyingGlassIcon size={14} />
        <input aria-label="Filter the log" placeholder="Filter, for example gain, looper or P05" value={filter.search} onChange={(e) => setFilter({ ...filter, search: e.target.value })} />
      </label>
      <div className="log-rows" ref={scroller} onScroll={onScroll}>
        {count === 0 ? (
          <div className="log-empty">
            {(summary?.total ?? 0) > 0 ? (
              <>
                <FunnelIcon size={28} />
                Nothing matches the filter
              </>
            ) : (
              <>
                <HandTapIcon size={28} />
                Nothing yet. Press a footswitch or turn a knob on the pedal.
              </>
            )}
          </div>
        ) : (
          <div style={{ height: count * rowH, position: "relative" }}>
            <div style={{ position: "absolute", top: view.start * rowH, left: 0, right: 0 }}>
              {view.rows.map((r, i) => (
                <div key={view.start + i} style={{ height: rowH }} className={(view.start + i) % 2 ? "stripe" : ""}>
                  <Row row={r} fresh={view.fresh.has(r.id)} raw={raw} />
                </div>
              ))}
            </div>
          </div>
        )}
      </div>
    </aside>
  );
}
