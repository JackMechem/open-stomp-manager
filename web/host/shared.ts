// What the page and the WebAssembly threads (workers) share: byte streams, the queue of threads to start, and each
// worker's box for the answers to its questions. The workers wait (Atomics.wait); the page never does.

/** Bytes coming in, as frames (a length, then the bytes): one writer (the page), one reader (a Rust thread). */
export const STREAMS = 16;
const HEAD = 16;
export const streamSize = (i: number) => HEAD + (i === 0 ? 1 << 20 : 256 << 10);
/** The largest frame (webhost's FRAME_MAX). */
export const FRAME_MAX = 128 << 10;
// ints: bytes written, bytes read, ended
const WROTE = 0;
const READ = 1;
const ENDED = 2;

/** Answers: state (0 waiting, 1 there), length (negative: an error, -(n + 1)), bytes in this part; then the bytes. */
export const BOX_HEAD = 16;
export const BOX_DATA = 1 << 20;

/** Threads to start: how many wait to be taken, the ring's ends, the next thread's id, idle workers; then pairs of
 *  thread id and argument. */
export const JOBS_HEAD = 8;
export const JOBS_MAX = 256;

export interface Shared {
  module: WebAssembly.Module;
  memory: WebAssembly.Memory;
  streams: SharedArrayBuffer[];
  jobs: SharedArrayBuffer;
  threads: number;
}

export function resetStream(sab: SharedArrayBuffer) {
  const n = new Int32Array(sab, 0, 4);
  Atomics.store(n, WROTE, 0);
  Atomics.store(n, READ, 0);
  Atomics.store(n, ENDED, 0);
}

function copyIn(ring: Uint8Array, at: number, b: Uint8Array) {
  const i = at % ring.length;
  const first = Math.min(b.length, ring.length - i);
  ring.set(b.subarray(0, first), i);
  if (first < b.length) ring.set(b.subarray(first), 0);
}

/** The page's end of a stream. What doesn't fit yet waits here. */
export class StreamWriter {
  private ints: Int32Array;
  private ring: Uint8Array;
  private waiting: Uint8Array[] = [];
  private timer = 0;
  private closing = false;
  constructor(sab: SharedArrayBuffer) {
    resetStream(sab);
    this.ints = new Int32Array(sab, 0, 4);
    this.ring = new Uint8Array(sab, HEAD);
  }
  push(b: Uint8Array) {
    if (this.closing) return;
    for (let i = 0; i < b.length || i === 0; i += FRAME_MAX) this.waiting.push(b.slice(i, i + FRAME_MAX));
    this.flush();
  }
  /** The reader gets what is left, then the end. */
  end() {
    this.closing = true;
    this.flush();
  }
  private flush = () => {
    clearTimeout(this.timer);
    let wrote = Atomics.load(this.ints, WROTE);
    while (this.waiting.length) {
      const b = this.waiting[0];
      const used = (wrote - Atomics.load(this.ints, READ)) | 0;
      if (this.ring.length - used < b.length + 4) break;
      copyIn(this.ring, wrote >>> 0, new Uint8Array(new Uint32Array([b.length]).buffer));
      copyIn(this.ring, (wrote + 4) >>> 0, b);
      wrote = (wrote + 4 + b.length) | 0;
      Atomics.store(this.ints, WROTE, wrote);
      this.waiting.shift();
    }
    if (this.waiting.length) this.timer = window.setTimeout(this.flush, 5);
    else if (this.closing) {
      Atomics.store(this.ints, ENDED, 1);
      // (the reader waits on WROTE: a change there wakes it)
      Atomics.notify(this.ints, WROTE);
    }
    Atomics.notify(this.ints, WROTE);
  };
}

/** A worker's end: the next frame, "timeout" or "ended". */
export function readFrame(sab: SharedArrayBuffer, timeoutMs: number): Uint8Array | "timeout" | "ended" {
  const n = new Int32Array(sab, 0, 4);
  const ring = new Uint8Array(sab, HEAD);
  const until = timeoutMs < 0 ? Infinity : performance.now() + timeoutMs;
  for (;;) {
    const read = Atomics.load(n, READ);
    const wrote = Atomics.load(n, WROTE);
    if (wrote !== read) {
      const take = (at: number, len: number) => {
        const out = new Uint8Array(len);
        const i = (at >>> 0) % ring.length;
        const first = Math.min(len, ring.length - i);
        out.set(ring.subarray(i, i + first));
        if (first < len) out.set(ring.subarray(0, len - first), first);
        return out;
      };
      const len = new Uint32Array(take(read, 4).buffer)[0];
      const b = take(read + 4, len);
      Atomics.store(n, READ, (read + 4 + len) | 0);
      return b;
    }
    if (Atomics.load(n, ENDED)) return "ended";
    const left = until - performance.now();
    if (left <= 0) return "timeout";
    // (at most a second at a time: an end set just before the wait would otherwise go unseen)
    Atomics.wait(n, WROTE, wrote, Math.min(left, 1000));
  }
}
