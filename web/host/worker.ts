// One WebAssembly thread at a time: the program's main thread, or whatever thread std::thread::spawn asks for next (the
// workers are reused: starting one takes far longer than a thread's work often does). Here are the system calls (WASI)
// and the host functions of shims/webhost; anything only the page can do is asked of it, waiting for the answer.

import { BOX_DATA, BOX_HEAD, JOBS_HEAD, JOBS_MAX, readFrame, type Shared } from "./shared";

const post = (m: unknown, t: Transferable[] = []) => (self as unknown as Worker).postMessage(m, t);
const enc = new TextEncoder();
const dec = new TextDecoder();

let shared: Shared;
const box = new SharedArrayBuffer(BOX_HEAD + BOX_DATA);
const boxInts = new Int32Array(box, 0, 4);
const boxBytes = new Uint8Array(box, BOX_HEAD);
const naps = new Int32Array(new SharedArrayBuffer(4));

/** Ask the page and wait. */
function ask(op: string, args: unknown, data: Uint8Array): { ok: boolean; bytes: Uint8Array } {
  Atomics.store(boxInts, 0, 0);
  post({ t: "ask", op, args, data }, [data.buffer as ArrayBuffer]);
  let out: Uint8Array | null = null;
  let at = 0;
  for (;;) {
    Atomics.wait(boxInts, 0, 0);
    const n = Atomics.load(boxInts, 1);
    const part = Atomics.load(boxInts, 2);
    out ??= new Uint8Array(n < 0 ? -(n + 1) : n);
    out.set(boxBytes.subarray(0, part), at);
    at += part;
    if (at >= out.length) return { ok: n >= 0, bytes: out };
    Atomics.store(boxInts, 0, 0);
    post({ t: "more" });
  }
}

const none = () => new Uint8Array(0);
/** A file call: its error number, and what came with it. */
function file(op: string, args: unknown, data: Uint8Array = none()): [number, Uint8Array] {
  const r = ask(`fs_${op}`, args, data);
  if (!r.ok) {
    console.error(dec.decode(r.bytes));
    return [29, none()]; // EIO
  }
  return [r.bytes[0], r.bytes.subarray(1)];
}
const json = (b: Uint8Array) => (b.length ? JSON.parse(dec.decode(b)) : null);

function imports() {
  const mem = () => new Uint8Array(shared.memory.buffer);
  const view = () => new DataView(shared.memory.buffer);
  /** (a copy: neither TextDecoder nor postMessage takes shared memory) */
  const bytes = (p: number, n: number): Uint8Array<ArrayBuffer> => {
    const out = new Uint8Array(n);
    out.set(mem().subarray(p >>> 0, (p >>> 0) + n));
    return out;
  };
  const text = (p: number, n: number) => dec.decode(bytes(p, n));
  let answer: Uint8Array = none();
  const lines = ["", "", ""];

  const vectors = (iovs: number, n: number) => {
    const v = view();
    return Array.from({ length: n }, (_, i) => [v.getUint32((iovs >>> 0) + i * 8, true), v.getUint32((iovs >>> 0) + i * 8 + 4, true)]);
  };
  const filestat = (p: number, s: { dir: boolean; size: number; time: number; ino: number }) => {
    const v = view();
    p >>>= 0;
    mem().fill(0, p, p + 64);
    v.setBigUint64(p + 8, BigInt(s.ino), true);
    v.setUint8(p + 16, s.dir ? 3 : 4);
    v.setBigUint64(p + 24, 1n, true);
    v.setBigUint64(p + 32, BigInt(s.size), true);
    const ns = BigInt(Math.floor(s.time)) * 1000000n;
    for (const o of [40, 48, 56]) v.setBigUint64(p + o, ns, true);
  };
  const env = [`OPEN_STOMP_THREADS=${shared.threads}`].map((s) => enc.encode(s + "\0"));

  const wasi = {
    args_sizes_get: (n: number, size: number) => (view().setUint32(n, 1, true), view().setUint32(size, 8, true), 0),
    args_get: (argv: number, buf: number) => (view().setUint32(argv, buf, true), mem().set(enc.encode("manager\0"), buf), 0),
    environ_sizes_get: (n: number, size: number) => (view().setUint32(n, env.length, true), view().setUint32(size, env.reduce((a, e) => a + e.length, 0), true), 0),
    environ_get: (ptrs: number, buf: number) => {
      env.forEach((e, i) => {
        view().setUint32(ptrs + i * 4, buf, true);
        mem().set(e, buf);
        buf += e.length;
      });
      return 0;
    },
    clock_time_get: (_id: number, _precision: bigint, out: number) => {
      const ms = performance.timeOrigin + performance.now();
      view().setBigUint64(out >>> 0, BigInt(Math.floor(ms * 1000)) * 1000n, true);
      return 0;
    },
    random_get: (p: number, n: number) => {
      for (let i = 0; i < n; i += 65536) mem().set(crypto.getRandomValues(new Uint8Array(Math.min(65536, n - i))), (p >>> 0) + i);
      return 0;
    },
    sched_yield: () => 0,
    proc_exit: (code: number) => {
      throw new Error(`the program ended (${code})`);
    },
    /** Only sleeping: the program polls nothing else. */
    poll_oneoff: (subs: number, events: number, n: number, out: number) => {
      const v = view();
      let first = Infinity;
      let who = 0;
      for (let i = 0; i < n; i++) {
        const p = (subs >>> 0) + i * 48;
        if (v.getUint8(p + 8) !== 0) continue;
        let ms = Number(v.getBigUint64(p + 24, true)) / 1e6;
        if (v.getUint16(p + 40, true) & 1) ms -= performance.timeOrigin + performance.now();
        if (ms < first) [first, who] = [ms, p];
      }
      if (first === Infinity) return 28;
      if (first > 0) Atomics.wait(naps, 0, 0, first);
      const e = events >>> 0;
      mem().fill(0, e, e + 32);
      v.setBigUint64(e, v.getBigUint64(who, true), true);
      v.setUint32(out >>> 0, 1, true);
      return 0;
    },
    fd_write: (fd: number, iovs: number, n: number, out: number) => {
      const parts = vectors(iovs, n).map(([p, len]) => bytes(p, len));
      const all = new Uint8Array(parts.reduce((a, b) => a + b.length, 0));
      parts.reduce((at, b) => (all.set(b, at), at + b.length), 0);
      const total = all.length;
      if (fd === 1 || fd === 2) {
        const t = (lines[fd] + dec.decode(all)).split("\n");
        lines[fd] = t.pop()!;
        for (const l of t) (fd === 2 ? console.warn : console.log)(l);
      } else {
        const [e] = file("write", fd, all);
        if (e) return e;
      }
      view().setUint32(out >>> 0, total, true);
      return 0;
    },
    fd_read: (fd: number, iovs: number, n: number, out: number) => {
      if (fd === 0) return view().setUint32(out >>> 0, 0, true), 0;
      const v = vectors(iovs, n);
      const [e, b] = file("read", [fd, v.reduce((a, [, len]) => a + len, 0)]);
      if (e) return e;
      let at = 0;
      for (const [p, len] of v) {
        mem().set(b.subarray(at, at + len), p);
        at += Math.min(len, b.length - at);
      }
      view().setUint32(out >>> 0, b.length, true);
      return 0;
    },
    fd_seek: (fd: number, by: bigint, whence: number, out: number) => {
      if (fd < 3) return 70;
      const [e, b] = file("seek", [fd, Number(by), whence]);
      if (!e) view().setBigUint64(out >>> 0, BigInt(json(b)), true);
      return e;
    },
    fd_close: (fd: number) => file("close", fd)[0],
    fd_sync: () => 0,
    fd_fdstat_get: (fd: number, out: number) => {
      let type = 2;
      if (fd >= 3) {
        const [e, b] = file("fstat", fd);
        if (e) return e;
        type = json(b).dir ? 3 : 4;
      }
      out >>>= 0;
      mem().fill(0, out, out + 24);
      view().setUint8(out, type);
      view().setBigUint64(out + 8, 0x1fffffffn, true);
      view().setBigUint64(out + 16, 0x1fffffffn, true);
      return 0;
    },
    fd_filestat_get: (fd: number, out: number) => {
      if (fd < 3) return filestat(out, { dir: false, size: 0, time: 0, ino: 0 }), 0;
      const [e, b] = file("fstat", fd);
      if (!e) filestat(out, json(b));
      return e;
    },
    fd_prestat_get: (fd: number, out: number) => {
      if (fd !== 3) return 8;
      view().setUint32(out, 0, true);
      view().setUint32(out + 4, 1, true);
      return 0;
    },
    fd_prestat_dir_name: (_fd: number, p: number) => (mem().set(enc.encode("/"), p), 0),
    fd_readdir: (fd: number, buf: number, len: number, cookie: bigint, used: number) => {
      const [e, b] = file("readdir", fd);
      if (e) return e;
      const list: { name: string; dir: boolean; ino: number }[] = json(b);
      buf >>>= 0;
      let at = 0;
      for (let i = Number(cookie); i < list.length && at < len; i++) {
        const name = enc.encode(list[i].name);
        const d = new Uint8Array(24 + name.length);
        const v = new DataView(d.buffer);
        v.setBigUint64(0, BigInt(i + 1), true);
        v.setBigUint64(8, BigInt(list[i].ino), true);
        v.setUint32(16, name.length, true);
        v.setUint8(20, list[i].dir ? 3 : 4);
        d.set(name, 24);
        const part = d.subarray(0, Math.min(d.length, len - at));
        mem().set(part, buf + at);
        at += part.length;
      }
      view().setUint32(used >>> 0, at, true);
      return 0;
    },
    path_open: (dir: number, _look: number, p: number, n: number, oflags: number, rights: bigint, _inh: bigint, flags: number, out: number) => {
      const write = (rights & 64n) !== 0n;
      const [e, b] = file("open", { dir, path: text(p, n), create: !!(oflags & 1), folder: !!(oflags & 2), fresh: !!(oflags & 4), empty: !!(oflags & 8), write, append: !!(flags & 1) });
      if (!e) view().setUint32(out >>> 0, json(b), true);
      return e;
    },
    path_filestat_get: (dir: number, _f: number, p: number, n: number, out: number) => {
      const [e, b] = file("stat", [dir, text(p, n)]);
      if (!e) filestat(out, json(b));
      return e;
    },
    path_create_directory: (dir: number, p: number, n: number) => file("mkdir", [dir, text(p, n)])[0],
    path_unlink_file: (dir: number, p: number, n: number) => file("unlink", [dir, text(p, n)])[0],
    path_remove_directory: (dir: number, p: number, n: number) => file("rmdir", [dir, text(p, n)])[0],
    path_rename: (a: number, p: number, n: number, b: number, q: number, m: number) => file("rename", [a, text(p, n), b, text(q, m)])[0],
    path_readlink: () => 28, // (no links here: EINVAL, as for a file that isn't one)
  };

  const host = {
    call: (op: number, on: number, a: number, an: number, d: number, dn: number) => {
      const r = ask(text(op, on), JSON.parse(text(a, an)), bytes(d, dn));
      answer = r.bytes;
      return r.ok ? answer.length : -(answer.length + 1);
    },
    take: (into: number, n: number) => {
      mem().set(answer.subarray(0, n), into >>> 0);
      answer = none();
    },
    post: (op: number, on: number, a: number, an: number, d: number, dn: number) => {
      const data = bytes(d, dn);
      post({ t: "tell", op: text(op, on), args: JSON.parse(text(a, an)), data }, [data.buffer as ArrayBuffer]);
    },
    stream_read: (id: number, timeout: number, into: number, cap: number) => {
      const sab = shared.streams[id];
      if (!sab) return -2;
      const f = readFrame(sab, timeout);
      if (f === "timeout") return -1;
      if (f === "ended") return -2;
      mem().set(f.subarray(0, cap), into >>> 0);
      return Math.min(f.length, cap);
    },
    utc_offset: (secs: number, local: number) => {
      const d = new Date(secs * 1000);
      const at = local ? new Date(d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate(), d.getUTCHours(), d.getUTCMinutes(), d.getUTCSeconds()) : d;
      return -at.getTimezoneOffset() * 60;
    },
  };

  const threads = {
    "thread-spawn": (arg: number) => {
      const j = new Int32Array(shared.jobs);
      // (two threads may start one at the same time: a lock around the queue's end)
      while (Atomics.compareExchange(j, 5, 0, 1) !== 0) Atomics.wait(j, 5, 1, 1);
      const end = Atomics.load(j, 2);
      const full = end - Atomics.load(j, 1) >= JOBS_MAX;
      const tid = Atomics.add(j, 3, 1);
      if (!full) {
        const i = JOBS_HEAD + (end % JOBS_MAX) * 2;
        Atomics.store(j, i, tid);
        Atomics.store(j, i + 1, arg);
        Atomics.store(j, 2, end + 1);
      }
      Atomics.store(j, 5, 0);
      Atomics.notify(j, 5);
      if (full) return -6; // EAGAIN
      const waiting = Atomics.add(j, 0, 1) + 1;
      Atomics.notify(j, 0, 1);
      if (waiting > Atomics.load(j, 4)) post({ t: "worker" });
      return tid;
    },
  };
  return { env: { memory: shared.memory }, wasi_snapshot_preview1: wasi, wasi: threads, stomp_host: host } as unknown as WebAssembly.Imports;
}

/** Take threads from the queue, for good. One instance serves them all, one after another (wasi_thread_start sets the
 *  stack and the thread's own data itself): a fit starts thousands of short threads. */
function serve() {
  const run = new WebAssembly.Instance(shared.module, imports()).exports.wasi_thread_start as (tid: number, arg: number) => void;
  const j = new Int32Array(shared.jobs);
  for (;;) {
    Atomics.add(j, 4, 1);
    let tid = 0;
    let arg = 0;
    for (;;) {
      const waiting = Atomics.load(j, 0);
      if (waiting === 0) {
        Atomics.wait(j, 0, 0);
        continue;
      }
      if (Atomics.compareExchange(j, 0, waiting, waiting - 1) !== waiting) continue;
      const i = JOBS_HEAD + (Atomics.add(j, 1, 1) % JOBS_MAX) * 2;
      tid = Atomics.load(j, i);
      arg = Atomics.load(j, i + 1);
      break;
    }
    Atomics.sub(j, 4, 1);
    run(tid, arg);
  }
}

self.onmessage = (e: MessageEvent<{ shared: Shared; main: boolean }>) => {
  shared = e.data.shared;
  post({ t: "box", box });
  try {
    if (!e.data.main) return serve();
    const inst = new WebAssembly.Instance(shared.module, imports());
    (inst.exports._start as () => void)();
  } catch (err) {
    post({ t: "crash", text: String((err as Error)?.stack ?? err) });
  }
};
