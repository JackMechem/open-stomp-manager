// Custom firmware (private): the EQ's response, ported from soran-firmware-mod firmware/dsp/eq_design.h
// (eqd_layout + eqd_response): the same band layout and clamps the pedal's audio uses, evaluated as the analog
// prototypes at the pre-warped frequency (exact for its bilinear-transformed RBJ biquads). The pedal computes
// in single precision with polynomial approximations; this uses doubles, a few thousandths of a dB away.

export const EQT_PARAM = 0;
export const EQT_G6 = 1;
export const EQT_G10 = 2;
const FS = 48000;
const LCUT_OFF = 20;
const HCUT_OFF = 20000;

type Kind = "peak" | "lshelf" | "hshelf" | "lcut" | "hcut";
export interface Band {
  kind: Kind;
  off: boolean;
  hz: number;
  db: number;
  q: number;
}

export const G6_HZ = [100, 220, 500, 1200, 2500, 6400];
export const G10_HZ = [31.25, 62.5, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];

const clamp = (v: number, lo: number, hi: number) => (!(v >= lo) ? lo : v > hi ? hi : v);

/** Type t's bands from its knob values (eq_design.h order) and its output level. */
export function layout(t: number, k: number[]): { bands: Band[]; level: number } {
  if (t === EQT_G6 || t === EQT_G10) {
    const f = t === EQT_G6 ? G6_HZ : G10_HZ;
    const bands = f.map((hz, i) => ({ kind: "peak" as Kind, off: false, hz, db: clamp(k[i] ?? 0, -12, 12), q: t === EQT_G6 ? 1.2 : 1.41 }));
    return { bands, level: clamp(k[f.length] ?? 0, -12, 12) };
  }
  const kind: Kind[] = ["lcut", "lshelf", "peak", "peak", "peak", "hshelf", "hcut"];
  const hzK = [0, 2, 4, 7, 10, 13, 14];
  const dbK = [-1, 1, 3, 6, 9, 12, -1];
  const qK = [-1, -1, 5, 8, 11, -1, -1];
  const bands = kind.map((kd, i) => ({
    kind: kd,
    hz: clamp(k[hzK[i]] ?? 0, 10, 24000),
    db: dbK[i] >= 0 ? clamp(k[dbK[i]] ?? 0, -24, 24) : 0,
    q: qK[i] >= 0 ? clamp(k[qK[i]] ?? 0.71, 0.2, 12) : Math.SQRT1_2,
    off: i === 0 ? !((k[0] ?? 0) > LCUT_OFF) : i === 6 ? !((k[14] ?? HCUT_OFF) < HCUT_OFF) : false,
  }));
  return { bands, level: clamp(k[15] ?? 0, -24, 24) };
}

/** |H|^2 of one band at W = tan(w/2) / tan(w0/2) (eqd_mag2). */
function mag2(b: Band, A: number, W: number) {
  const W2 = W * W;
  const d = (1 - W) * (1 + W);
  switch (b.kind) {
    case "peak": {
      const u = (A * W) / b.q;
      const v = W / (A * b.q);
      return (d * d + u * u) / (d * d + v * v);
    }
    case "lshelf": {
      const p = A - W2;
      const q = 1 - A * W2;
      const r = 2 * A * W2;
      return (A * A * (p * p + r)) / (q * q + r);
    }
    case "hshelf": {
      const p = A - W2;
      const q = 1 - A * W2;
      const r = 2 * A * W2;
      return (A * A * (q * q + r)) / (p * p + r);
    }
    case "lcut": {
      const W4 = W2 * W2;
      return W4 / (1 + W4);
    }
    default:
      return 1 / (1 + W2 * W2);
  }
}

/** The settled response of type t with knob values k (level included), in dB, at each frequency. */
export function response(t: number, k: number[], hz: number[]): number[] {
  const { bands, level } = layout(t, k);
  const pre = bands.map((b) => {
    const f = clamp(b.hz, 10, b.kind === "hcut" ? 0.4995 * FS : 0.45 * FS);
    return { t0: Math.tan((Math.PI * f) / FS), A: 10 ** (b.db / 40) };
  });
  return hz.map((f) => {
    const tw = Math.tan((Math.PI * clamp(f, 1, 0.49 * FS)) / FS);
    let g = 1;
    bands.forEach((b, i) => {
      const cut = b.kind === "lcut" || b.kind === "hcut";
      if (b.off || (!cut && b.db === 0)) return;
      g *= mag2(b, pre[i].A, tw / pre[i].t0);
    });
    return 10 * Math.log10(g) + level;
  });
}
