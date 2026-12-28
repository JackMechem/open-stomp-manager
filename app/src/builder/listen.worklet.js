// Effect Builder: plays the drawn effect in the browser's audio thread, with the pedal's own code (player.wasm). Loaded as
// text and started from a blob (listen.ts). It works in the pedal's 32-sample blocks, at 48 kHz.
const FLOATS = 1 << 20;
class Player extends AudioWorkletProcessor {
  constructor({ processorOptions }) {
    super();
    this.module = processorOptions.module;
    this.on = 1;
    this.knobs = [];
    this.fade = 0; // a new program fades in
    this.peak = 0;
    this.blocks = 0;
    this.port.onmessage = ({ data: m }) => {
      if (m.program) this.load(m);
      if (m.knobs) this.knobs = m.knobs;
      if (m.on != null) this.on = m.on ? 1 : 0;
    };
  }
  load({ program, live, stereo }) {
    if (!live || !this.w) {
      const w = new WebAssembly.Instance(this.module, {}).exports;
      w._initialize();
      this.base = w.memory.buffer.byteLength;
      w.memory.grow((FLOATS * 4) >> 16);
      this.w = null;
      new Uint8Array(w.memory.buffer).set(program, w.graph_program());
      if (!w.graph_start(this.base, FLOATS, sampleRate)) return this.port.postMessage({ failed: true });
      this.w = w;
      this.call = w.graph_call();
      this.f = new Float32Array(w.memory.buffer);
      this.v = new DataView(w.memory.buffer);
      this.fade = 0;
    } else new Uint8Array(this.w.memory.buffer).set(program, this.w.graph_program());
    this.stereo = stereo;
  }
  process([input], [out]) {
    const n = out[0].length, l = input[0], r = input[1] ?? l;
    if (!this.w || !l) return true;
    const f = this.f, v = this.v, c = this.call, x = (c + 80) >> 2, y = (c + 336) >> 2;
    for (let at = 0; at < n; at += 32) {
      v.setInt32(c + 8, 32, true);
      v.setInt32(c + 12, this.on, true);
      v.setFloat32(c + 16, 32 / 512, true);
      v.setFloat32(c + 20, 120, true);
      v.setInt32(c + 40, this.stereo ? 2 : 1, true);
      for (let k = 0; k < 8; k++) f[((c + 48) >> 2) + k] = this.knobs[k] ?? 0;
      for (let i = 0; i < 32; i++) {
        f[x + i] = this.stereo ? l[at + i] : 0.5 * (l[at + i] + r[at + i]);
        f[y + i] = r[at + i];
      }
      this.w.graph_process();
      for (let i = 0; i < 32; i++) {
        if (this.fade < 1) this.fade = Math.min(1, this.fade + 1 / 480);
        const a = f[x + i] * this.fade, b = this.stereo ? f[y + i] * this.fade : a;
        this.peak = Math.max(this.peak, Math.abs(a), Math.abs(b));
        // (never louder than full scale: what is drawn can be anything)
        out[0][at + i] = a > 1 ? 1 : a < -1 ? -1 : a || 0;
        if (out[1]) out[1][at + i] = b > 1 ? 1 : b < -1 ? -1 : b || 0;
      }
    }
    if (++this.blocks % 20 === 0) {
      this.port.postMessage({ peak: this.peak });
      this.peak = 0;
    }
    return true;
  }
}
registerProcessor("effect-builder", Player);
