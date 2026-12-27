// Runs the Manager's Rust side (WebAssembly, in workers) and answers what it asks of the page. The app's own code
// reaches it as on the desktop: `invoke` and `listen` (tauri.ts stands in for Tauri's packages).

import { audioCommands, onPassthrough } from "./audio";
import { deviceOps, letGo, remember, useStreams } from "./devices";
import { download, fsOps, loadFiles, removeTree } from "./fs";
import { BOX_DATA, BOX_HEAD, JOBS_HEAD, JOBS_MAX, STREAMS, StreamWriter, streamSize, type Shared } from "./shared";
import wasmUrl from "../dist-wasm/manager.wasm?url";

const enc = new TextEncoder();
const dec = new TextDecoder();

// ───────── events and commands ─────────

type Listener = (e: { payload: unknown }) => void;
const listeners = new Map<string, Set<Listener>>();
export function on(event: string, f: Listener) {
  if (!listeners.has(event)) listeners.set(event, new Set());
  listeners.get(event)!.add(f);
  return () => void listeners.get(event)!.delete(f);
}
export const emit = (event: string, payload: unknown) => listeners.get(event)?.forEach((f) => f({ payload }));
onPassthrough((s) => emit("passthrough", s));

let calls: StreamWriter;
let nextCall = 1;
const pending = new Map<number, { ok: (v: unknown) => void; no: (e: unknown) => void }>();
let started: () => void;
const ready = new Promise<void>((r) => (started = r));

export async function run(cmd: string, args: unknown): Promise<unknown> {
  if (cmd in audioCommands) return audioCommands[cmd](args);
  await ready;
  return new Promise((ok, no) => {
    const id = nextCall++;
    pending.set(id, { ok, no });
    calls.push(enc.encode(JSON.stringify({ id, cmd, args: args ?? {} })));
  });
}

// ───────── what the Rust side asks for ─────────

/** GitHub doesn't let a page download a release's files, so the site has copies (web/firmware.mjs). */
const RELEASES = "https://api.github.com/repos/JackMechem/open-stomp-firmware/releases";
const ASSETS = /^https:\/\/github\.com\/JackMechem\/open-stomp-firmware\/releases\/download\/[^/]+\/([A-Za-z0-9._-]+)$/;
const mirror = (url: string) => {
  if (url.startsWith(RELEASES)) return new URL("firmware/releases.json", document.baseURI).href;
  const m = ASSETS.exec(url);
  return m ? new URL(`firmware/${m[1]}`, document.baseURI).href : url;
};

async function get({ method, url, headers, timeout }: { method: string; url: string; headers: [string, string][]; timeout: number }, body: Uint8Array) {
  const signal = AbortSignal.timeout(timeout);
  const where = mirror(url);
  let r: Response;
  try {
    r = await fetch(where, { method, headers: where === url ? headers : [], body: method === "GET" ? undefined : (body as Uint8Array<ArrayBuffer>), signal, credentials: "omit", cache: where === url ? "default" : "no-cache" });
  } catch (e) {
    throw new Error(signal.aborted ? "timed out" : navigator.onLine ? "the browser couldn't connect" : "this computer is offline", { cause: e });
  }
  const b = new Uint8Array(await r.arrayBuffer());
  const head = enc.encode(JSON.stringify({ status: r.status }) + "\n");
  const out = new Uint8Array(head.length + b.length);
  out.set(head);
  out.set(b, head.length);
  return out;
}

let toneAnswer = "";
const tones = new BroadcastChannel("open-stomp-tone3000");
tones.onmessage = (e) => (toneAnswer = String(e.data));

export let showFolder: (dir: string) => void = () => {};
export const onShowFolder = (f: (dir: string) => void) => (showFolder = f);

function openTab(url: string) {
  // (no `noopener`: the browser would then not say whether it opened)
  const w = window.open(url, "_blank");
  if (!w) throw new Error("the browser blocked the new tab. Allow pop-ups for this page and try again");
}

/* eslint-disable @typescript-eslint/no-explicit-any */
const ops: Record<string, (a: any, data: Uint8Array) => unknown> = {
  ...fsOps,
  ...deviceOps,
  fetch: get,
  open_url: openTab,
  open_folder: (dir: string) => showFolder(dir),
  download: (path: string) => download(path),
  title: (t: string) => void (document.title = t),
  reload: () => location.reload(),
  /** Where TONE3000 sends the user back to: a page of ours, or the desktop Manager's address when run from there. */
  t3k_redirect: () => (location.origin === "http://127.0.0.1:47813" ? `${location.origin}/callback` : new URL("tone3000.html", document.baseURI).href),
  t3k_open: (url: string) => {
    toneAnswer = "";
    removeTree("/tmp/open-stomp-tone3000");
    openTab(url);
  },
  t3k_answer: () => {
    const a = toneAnswer;
    toneAnswer = "";
    return enc.encode(a);
  },
  event: (name: string, data) => emit(name, JSON.parse(dec.decode(data))),
  ready: () => started(),
  reply: ({ id, ok, raw }: { id: number; ok: boolean; raw?: boolean }, data) => {
    const p = pending.get(id);
    pending.delete(id);
    if (!ok) p?.no(dec.decode(data));
    else p?.ok(raw ? data.buffer : JSON.parse(dec.decode(data)));
  },
};

async function answer(op: string, args: unknown, data: Uint8Array): Promise<{ ok: boolean; bytes: Uint8Array }> {
  try {
    if (!(op in ops)) throw new Error(`the page has no “${op}”`);
    let v = ops[op](args, data);
    if (v instanceof Promise) v = await v;
    return { ok: true, bytes: v instanceof Uint8Array ? v : v === undefined ? new Uint8Array(0) : enc.encode(JSON.stringify(v)) };
  } catch (e) {
    return { ok: false, bytes: enc.encode(e instanceof Error ? e.message : String(e)) };
  }
}

// ───────── the workers ─────────

let shared: Shared;
let onCrash: (text: string) => void = () => {};
const MOST_WORKERS = 64;
let workers = 0;

function addWorker(main = false) {
  if (workers >= MOST_WORKERS) return;
  workers++;
  const w = new Worker(new URL("./worker.ts", import.meta.url), { type: "module", name: main ? "manager" : "thread" });
  let ints: Int32Array;
  let bytes: Uint8Array;
  let rest: { ok: boolean; bytes: Uint8Array; at: number } | null = null;
  const send = () => {
    if (!rest) return;
    const part = rest.bytes.subarray(rest.at, rest.at + BOX_DATA);
    bytes.set(part);
    rest.at += part.length;
    ints[1] = rest.ok ? rest.bytes.length : -(rest.bytes.length + 1);
    ints[2] = part.length;
    Atomics.store(ints, 0, 1);
    Atomics.notify(ints, 0);
    if (rest.at >= rest.bytes.length) rest = null;
  };
  w.onmessage = async ({ data: m }) => {
    if (m.t === "box") {
      ints = new Int32Array(m.box, 0, 4);
      bytes = new Uint8Array(m.box, BOX_HEAD);
    } else if (m.t === "ask") {
      rest = { ...(await answer(m.op, m.args, m.data)), at: 0 };
      send();
    } else if (m.t === "more") send();
    else if (m.t === "tell") {
      const r = await answer(m.op, m.args, m.data);
      if (!r.ok) console.error(m.op, dec.decode(r.bytes));
    } else if (m.t === "worker") addWorker();
    else if (m.t === "crash") {
      console.error(m.text);
      onCrash(m.text);
    }
  };
  w.onerror = (e) => onCrash(e.message || "a part of the Manager couldn't be loaded");
  w.postMessage({ shared, main });
}

export async function startManager(crashed: (text: string) => void) {
  onCrash = crashed;
  const [module] = await Promise.all([WebAssembly.compileStreaming(fetch(wasmUrl)), loadFiles(), remember()]);
  const cores = navigator.hardwareConcurrency || 4;
  shared = {
    module,
    // (the module's own limits: 1 GB at most, web/build.mjs checks)
    memory: new WebAssembly.Memory({ initial: 1024, maximum: 16384, shared: true }),
    streams: Array.from({ length: STREAMS }, (_, i) => new SharedArrayBuffer(streamSize(i))),
    jobs: new SharedArrayBuffer((JOBS_HEAD + JOBS_MAX * 2) * 4),
    // (one core left for the page and the pedal)
    threads: Math.max(1, Math.min(16, cores - 1)),
  };
  new Int32Array(shared.jobs)[3] = 1;
  useStreams(shared.streams);
  calls = new StreamWriter(shared.streams[0]);
  for (let i = 0; i < 6; i++) addWorker();
  addWorker(true);
  window.addEventListener("pagehide", letGo);
}
