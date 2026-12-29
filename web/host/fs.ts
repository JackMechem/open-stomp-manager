// The Manager's files, in the browser: a small file system in memory, its folders kept in IndexedDB between visits
// (Documents, Pictures and the app's own). Files the user picks go to /picked, files they save to /Downloads: writing
// one there downloads it. Error numbers are WASI's.

interface Node {
  dir: boolean;
  data: Uint8Array;
  size: number;
  time: number;
  ino: number;
}
interface Open {
  path: string;
  node: Node;
  at: number;
  append: boolean;
  wrote: boolean;
}

const NOENT = 44;
const EXIST = 20;
const BADF = 8;
const ISDIR = 31;
const NOTDIR = 54;
const NOTEMPTY = 55;

const KEPT = ["/Documents/", "/Pictures/", "/app/"];
const nodes = new Map<string, Node>();
const open = new Map<number, Open>();
let nextFd = 4;
let ino = 1;
const saves = new Set<string>();
const changed = new Set<() => void>();

const folder = (): Node => ({ dir: true, data: new Uint8Array(0), size: 0, time: Date.now(), ino: ino++ });
for (const d of ["/", "/tmp", "/picked", "/Downloads", "/Documents", "/Pictures", "/app", "/app/data", "/app/cache", "/app/config", "/app/resources"]) nodes.set(d, folder());

const parent = (p: string) => p.slice(0, p.lastIndexOf("/")) || "/";
const nameOf = (p: string) => p.slice(p.lastIndexOf("/") + 1);
function resolve(fd: number, p: string) {
  const base = fd === 3 ? "" : (open.get(fd)?.path ?? "");
  const out: string[] = [];
  for (const part of `${p.startsWith("/") ? "" : base}/${p}`.split("/")) {
    if (part === "..") out.pop();
    else if (part && part !== ".") out.push(part);
  }
  return "/" + out.join("/");
}
const kids = (dir: string) => {
  const at = dir === "/" ? "/" : dir + "/";
  return [...nodes].filter(([p]) => p !== "/" && p.startsWith(at) && !p.slice(at.length).includes("/")).map(([p, n]) => ({ name: nameOf(p), path: p, node: n }));
};

// ───────── kept between visits ─────────

let db: IDBDatabase | null = null;
let trouble: ((why: string) => void) | null = null;
export const onStorageTrouble = (f: (why: string) => void) => (trouble = f);

function store(change: (s: IDBObjectStore) => void) {
  if (!db) return;
  const t = db.transaction("files", "readwrite");
  change(t.objectStore("files"));
  t.onerror = t.onabort = () => trouble?.(String(t.error ?? "the browser's storage is full"));
}
const kept = (p: string) => KEPT.some((k) => p.startsWith(k));
const keep = (p: string, n: Node) => kept(p) && store((s) => s.put({ dir: n.dir, time: n.time, data: n.data.slice(0, n.size) }, p));
const forget = (p: string) => kept(p) && store((s) => s.delete(p));

export async function loadFiles() {
  try {
    db = await new Promise((ok, no) => {
      const r = indexedDB.open("open-stomp-manager", 1);
      r.onupgradeneeded = () => r.result.createObjectStore("files");
      r.onsuccess = () => ok(r.result);
      r.onerror = () => no(r.error);
    });
    await new Promise<void>((ok, no) => {
      const r = db!.transaction("files").objectStore("files").openCursor();
      r.onerror = () => no(r.error);
      r.onsuccess = () => {
        const c = r.result;
        if (!c) return ok();
        const v = c.value as { dir: boolean; time: number; data: Uint8Array };
        nodes.set(String(c.key), { dir: v.dir, data: v.data, size: v.data.length, time: v.time, ino: ino++ });
        c.continue();
      };
    });
    void navigator.storage?.persist?.();
  } catch (e) {
    db = null;
    trouble?.(String(e));
  }
}

// ───────── for the page ─────────

export function putFile(path: string, data: Uint8Array) {
  for (let d = parent(path); !nodes.has(d); d = parent(d)) {
    nodes.set(d, folder());
    keep(d, nodes.get(d)!);
  }
  const n: Node = { dir: false, data, size: data.length, time: Date.now(), ino: ino++ };
  nodes.set(path, n);
  keep(path, n);
  changed.forEach((f) => f());
}
export const getFile = (path: string) => {
  const n = nodes.get(path);
  return n && !n.dir ? n.data.slice(0, n.size) : null;
};
export function removeTree(path: string) {
  for (const p of [...nodes.keys()]) {
    if (p !== path && !p.startsWith(path + "/")) continue;
    nodes.delete(p);
    forget(p);
  }
  changed.forEach((f) => f());
}
export const listFolder = (dir: string) => kids(dir).filter((k) => !k.node.dir).map((k) => ({ name: k.name, path: k.path, size: k.node.size, time: k.node.time })).sort((a, b) => b.time - a.time);
export const onFiles = (f: () => void) => (changed.add(f), () => void changed.delete(f));

/** The next file written to `path` is downloaded. */
export function expectSave(path: string) {
  nodes.delete(path);
  saves.add(path);
}
export function download(path: string) {
  const data = getFile(path);
  if (!data) return;
  const a = document.createElement("a");
  a.href = URL.createObjectURL(new Blob([data as Uint8Array<ArrayBuffer>]));
  a.download = nameOf(path);
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 60000);
}

/** Pedal backups are too precious for a browser's storage alone, which can be cleared: they are downloaded too. */
const PRECIOUS = /^\/Documents\/Open Stomp\/(Backups\/[^/]+\.bin|Data\/[^/]+\.osdata)$/;

function written(path: string, fresh: boolean) {
  const n = nodes.get(path);
  if (!n) return;
  keep(path, n);
  changed.forEach((f) => f());
  if (saves.delete(path) || (fresh && PRECIOUS.test(path))) download(path);
}

// ───────── system calls (host/worker.ts) ─────────

const enc = new TextEncoder();
const err = (n: number) => new Uint8Array([n]);
const ok = (v?: unknown) => {
  const b = v === undefined ? new Uint8Array(0) : enc.encode(JSON.stringify(v));
  const out = new Uint8Array(1 + b.length);
  out.set(b, 1);
  return out;
};
const stat = (n: Node) => ok({ dir: n.dir, size: n.size, time: n.time, ino: n.ino });

function grow(n: Node, size: number) {
  if (size > n.data.length) {
    const d = new Uint8Array(Math.max(size, n.data.length * 2, 4096));
    d.set(n.data.subarray(0, n.size));
    n.data = d;
  }
  n.size = Math.max(n.size, size);
}

/* eslint-disable @typescript-eslint/no-explicit-any */
export const fsOps: Record<string, (a: any, data: Uint8Array) => Uint8Array> = {
  fs_open({ dir, path, create, folder: wantDir, fresh, empty, write, append }) {
    const p = resolve(dir, path);
    let n = nodes.get(p);
    let isNew = false;
    if (n && create && fresh) return err(EXIST);
    if (n && wantDir && !n.dir) return err(NOTDIR);
    if (n?.dir && write) return err(ISDIR);
    if (!n) {
      if (!create) return err(NOENT);
      if (!nodes.get(parent(p))?.dir) return err(NOENT);
      n = { dir: false, data: new Uint8Array(0), size: 0, time: Date.now(), ino: ino++ };
      nodes.set(p, n);
      isNew = true;
    } else if (empty) {
      n.data = new Uint8Array(0);
      n.size = 0;
      isNew = true;
    }
    const fd = nextFd++;
    open.set(fd, { path: p, node: n, at: 0, append, wrote: isNew && !n.dir });
    return ok(fd);
  },
  fs_close(fd: number) {
    const f = open.get(fd);
    if (!f) return err(BADF);
    open.delete(fd);
    if (f.wrote && nodes.get(f.path) === f.node) written(f.path, true);
    return ok();
  },
  fs_read([fd, len]: [number, number]) {
    const f = open.get(fd);
    if (!f) return err(BADF);
    const b = f.node.data.subarray(f.at, Math.min(f.at + len, f.node.size));
    f.at += b.length;
    const out = new Uint8Array(1 + b.length);
    out.set(b, 1);
    return out;
  },
  fs_write(fd: number, data) {
    const f = open.get(fd);
    if (!f) return err(BADF);
    if (f.append) f.at = f.node.size;
    grow(f.node, f.at + data.length);
    f.node.data.set(data, f.at);
    f.at += data.length;
    f.node.time = Date.now();
    f.wrote = true;
    return ok();
  },
  fs_seek([fd, by, whence]: [number, number, number]) {
    const f = open.get(fd);
    if (!f) return err(BADF);
    f.at = Math.max(0, by + (whence === 0 ? 0 : whence === 1 ? f.at : f.node.size));
    return ok(f.at);
  },
  fs_fstat(fd: number) {
    if (fd === 3) return stat(nodes.get("/")!);
    const f = open.get(fd);
    return f ? stat(f.node) : err(BADF);
  },
  fs_stat([dir, path]: [number, string]) {
    const n = nodes.get(resolve(dir, path));
    return n ? stat(n) : err(NOENT);
  },
  fs_readdir(fd: number) {
    const p = fd === 3 ? "/" : open.get(fd)?.path;
    if (p == null) return err(BADF);
    return ok(kids(p).map((k) => ({ name: k.name, dir: k.node.dir, ino: k.node.ino })));
  },
  fs_mkdir([dir, path]: [number, string]) {
    const p = resolve(dir, path);
    if (nodes.has(p)) return err(EXIST);
    if (!nodes.get(parent(p))?.dir) return err(NOENT);
    nodes.set(p, folder());
    keep(p, nodes.get(p)!);
    return ok();
  },
  fs_unlink([dir, path]: [number, string]) {
    const p = resolve(dir, path);
    const n = nodes.get(p);
    if (!n) return err(NOENT);
    if (n.dir) return err(ISDIR);
    nodes.delete(p);
    forget(p);
    changed.forEach((f) => f());
    return ok();
  },
  fs_rmdir([dir, path]: [number, string]) {
    const p = resolve(dir, path);
    const n = nodes.get(p);
    if (!n) return err(NOENT);
    if (!n.dir) return err(NOTDIR);
    if (kids(p).length) return err(NOTEMPTY);
    nodes.delete(p);
    forget(p);
    return ok();
  },
  fs_rename([a, from, b, to]: [number, string, number, string]) {
    const [p, q] = [resolve(a, from), resolve(b, to)];
    const n = nodes.get(p);
    if (!n) return err(NOENT);
    for (const [path, node] of [...nodes]) {
      if (path !== p && !path.startsWith(p + "/")) continue;
      nodes.delete(path);
      forget(path);
      nodes.set(q + path.slice(p.length), node);
      if (path !== p) keep(q + path.slice(p.length), node);
    }
    if (n.dir) keep(q, n);
    else written(q, true);
    return ok();
  },
};
