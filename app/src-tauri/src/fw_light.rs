//! Open Stomp firmware build 73: the Amp's **Fitted Filter** engine (internally "Light"; key `amp_mode` 1). It plays a
//! cheap stand-in for the slot's NAM model,
//! `y = G2 ⊛ (f(G1 ⊛ x + b) − f(b))`: two 512-tap filters around a piecewise-linear curve (64 segments on −4..4), fitted
//! to the model on this computer and stored beside it in its NAM slot (the slot's last 4 KB) as an "OSLT" blob
//! (open-stomp-firmware: firmware/dsp/nam_light.h). A port of the firmware's `tools/namlight.py` without an ML framework:
//!
//! * [`Native`]: the firmware's own NAM engine (firmware/dsp/nam_a2.cpp) on the slot's "osnam" payload, the same f32
//!   arithmetic in the same order, so the fit's target is exactly what the pedal plays in Native;
//! * [`fit`]: Adam on random segments of the training signal; the loss is the error-to-signal ratio plus 0.1 × the
//!   mean log-magnitude distance of three STFTs; the gradients are written out by hand (FFT convolutions with rustfft)
//!   and the batch is spread over threads. Then G2, which the output is linear in, is solved for by least squares
//!   (Levinson), kept if that is closer;
//! * [`blob`]: the OSLT bytes (int16 taps), bound to the model by its payload CRC: the pedal ignores Light data made
//!   for another model.
//!
//! [`make`] does all of it for one slot's payload.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use rustfft::num_complex::Complex;
use rustfft::num_traits::Float;
use rustfft::{Fft, FftNum, FftPlanner};

use crate::fw_convert::crc32;

/// The first firmware build with Light (amp_mode / cab_len, the OSLT blob).
pub const LIGHT_BUILD: u32 = 73;
/// Where a NAM slot's Light data starts, from the slot's start (nam_light.h LIGHT_OFF), and its largest size.
pub const LIGHT_OFF: u32 = 0x3000;
pub const LIGHT_MAX: usize = 4096;
/// The bytes read to tell whether a slot has Light data for its model (the blob's fixed fields).
pub const HEAD: usize = 44;
/// Taps per filter, curve segments, the curve's range (−R..R).
pub const TAPS: usize = 512;
pub const SEGMENTS: usize = 64;
pub const RANGE: f64 = 4.0;
/// The STFT sizes of the spectral loss (hop n/4, Hann window) and its weight.
const STFT_SIZES: [usize; 3] = [256, 1024, 4096];
const SPEC_WEIGHT: f64 = 0.1;
const LOG_EPS: f64 = 1e-5;

fn rd32(p: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(p[at..at + 4].try_into().unwrap())
}

fn rdf(p: &[u8], at: usize) -> f32 {
    f32::from_bits(rd32(p, at))
}

fn threads(work: usize) -> usize {
    std::thread::available_parallelism().map_or(1, |t| t.get()).clamp(1, 16).min(work.max(1))
}

// ───────────────────────────── the Native engine (nam_a2.cpp) ─────────────────────────────

const MAX_C: usize = 8;
/// nam_a2.cpp's pools, for its checks: the weights, the history, and its internal block (ring headroom).
const MAX_WEIGHTS: u32 = 4096;
const ARENA: u32 = MAX_WEIGHTS + 24576;
const MAXB: u32 = 32;

#[derive(Debug)]
struct Layer {
    k: usize,
    d: usize,
    slope: f32,
    conv_w: Vec<f32>,
    conv_b: Vec<f32>,
    mix_w: Vec<f32>,
    l1_w: Vec<f32>,
    l1_b: Vec<f32>,
}

/// A model as the pedal plays it: the A2-Lite WaveNet in a slot's "osnam" payload (tools/nam2os.py).
#[derive(Debug)]
pub struct Native {
    c: usize,
    layers: Vec<Layer>,
    rech: Vec<f32>,
    head_w: Vec<f32>,
    head_b: f32,
    head_k: usize,
    head_scale: f32,
}

impl Native {
    /// nam_validate's checks, then the weights. Layout: "OSNM", u32 version 1, u32 C, u32 layers, u32 head taps, f32
    /// head scale, f32 sample rate, name (to byte 60); per layer u32 k, u32 dilation, f32 slope; then the f32 weights.
    pub fn parse(p: &[u8]) -> Result<Native, String> {
        if p.len() < 60 || &p[..4] != b"OSNM" || rd32(p, 4) != 1 {
            return Err("it isn't a model the pedal plays".into());
        }
        let (c, l, hk) = (rd32(p, 8), rd32(p, 12), rd32(p, 16));
        if !(1..=MAX_C as u32).contains(&c) || !(1..=32).contains(&l) || !(1..=32).contains(&hk) {
            return Err("its sizes are out of range".into());
        }
        let (c, l, hk) = (c as usize, l as usize, hk as usize);
        if p.len() < 60 + l * 12 {
            return Err("it is cut short".into());
        }
        let (mut nw, mut pool) = (c as u32, 0u32);
        for i in 0..l {
            let (k, d) = (rd32(p, 60 + i * 12), rd32(p, 64 + i * 12));
            if !(1..=64).contains(&k) || !(1..=4096).contains(&d) {
                return Err("a layer's sizes are out of range".into());
            }
            nw += k * (c * c) as u32 + 3 * c as u32 + (c * c) as u32;
            pool += ((k - 1) * d + MAXB) * c as u32;
        }
        nw += (hk * c) as u32 + 1;
        if nw > MAX_WEIGHTS || 60 + l * 12 + nw as usize * 4 != p.len() {
            return Err("its weights don't match its sizes".into());
        }
        if ((nw + 1) & !1) + pool > ARENA {
            return Err("it is too large for the pedal".into());
        }
        // (nam_process plays these; any other count is silence)
        if ![2, 3, 4, 8].contains(&c) {
            return Err(format!("the pedal doesn't play models with {c} channels"));
        }
        let mut at = 60 + l * 12;
        let mut take = |n: usize| {
            let v: Vec<f32> = (0..n).map(|i| rdf(p, at + 4 * i)).collect();
            at += 4 * n;
            v
        };
        let rech = take(c);
        let mut layers = Vec::with_capacity(l);
        for i in 0..l {
            let (k, d, slope) = (rd32(p, 60 + i * 12) as usize, rd32(p, 64 + i * 12) as usize, rdf(p, 68 + i * 12));
            layers.push(Layer { k, d, slope, conv_w: take(k * c * c), conv_b: take(c), mix_w: take(c), l1_w: take(c * c), l1_b: take(c) });
        }
        let head_w = take(hk * c);
        let head_b = take(1)[0];
        Ok(Native { c, layers, rech, head_w, head_b, head_k: hk, head_scale: rdf(p, 20) })
    }

    /// The receptive field with the head (nam_rf): after this many samples the output depends on the input only.
    pub fn rf(&self) -> usize {
        1 + self.layers.iter().map(|l| (l.k - 1) * l.d).sum::<usize>() + self.head_k - 1
    }

    /// What the pedal plays for `x` from a fresh load (nam_load: cleared, then `rf` samples of silence), as
    /// harness/nam_run. Exactly: the WaveNet has no state beyond its receptive field, so the signal is cut into one
    /// piece per thread, each started `rf` samples early from a cleared state.
    pub fn render(&self, x: &[f32]) -> Vec<f32> {
        let n = x.len();
        let per = n.div_ceil(threads(n / 4096)).max(1);
        let rf = self.rf();
        let mut out = vec![0f32; n];
        std::thread::scope(|s| {
            for (i, o) in out.chunks_mut(per).enumerate() {
                s.spawn(move || {
                    let s0 = i * per;
                    let mut r = Run::new(self);
                    for j in 0..rf {
                        let at = (s0 + j).checked_sub(rf);
                        r.step(at.map_or(0.0, |a| x[a]));
                    }
                    for (k, y) in o.iter_mut().enumerate() {
                        *y = r.step(x[s0 + k]);
                    }
                });
            }
        });
        out
    }
}

/// A model running: each layer's input history (a power-of-two ring of frames) and the head's.
struct Run<'a> {
    m: &'a Native,
    rings: Vec<Vec<f32>>,
    masks: Vec<usize>,
    head: Vec<f32>,
    hmask: usize,
    t: usize,
}

impl<'a> Run<'a> {
    fn new(m: &'a Native) -> Run<'a> {
        let frames: Vec<usize> = m.layers.iter().map(|l| ((l.k - 1) * l.d + 1).next_power_of_two()).collect();
        let hf = m.head_k.next_power_of_two();
        Run {
            m,
            rings: frames.iter().map(|f| vec![0.0; f * m.c]).collect(),
            masks: frames.iter().map(|f| f - 1).collect(),
            head: vec![0.0; hf * m.c],
            hmask: hf - 1,
            t: 0,
        }
    }

    /// One sample, as run_block computes each one: bias + mix-in, then the taps in order, inputs in order. (Indexed
    /// loops, as the C++: the order of the sums is the point.)
    #[allow(clippy::needless_range_loop)]
    fn step(&mut self, x: f32) -> f32 {
        let m = self.m;
        let c = m.c;
        let mut a = [0f32; MAX_C];
        for i in 0..c {
            a[i] = m.rech[i] * x;
        }
        let mut hs = [0f32; MAX_C];
        for (li, ly) in m.layers.iter().enumerate() {
            let mask = self.masks[li];
            let ring = &mut self.rings[li];
            let pos = self.t & mask;
            ring[pos * c..pos * c + c].copy_from_slice(&a[..c]);
            let mut z = [0f32; MAX_C];
            for o in 0..c {
                z[o] = ly.conv_b[o] + ly.mix_w[o] * x;
            }
            for j in 0..ly.k {
                let f = self.t.wrapping_sub((ly.k - 1 - j) * ly.d) & mask;
                let h = &ring[f * c..f * c + c];
                let w = &ly.conv_w[j * c * c..(j + 1) * c * c];
                for o in 0..c {
                    let mut acc = z[o];
                    for i in 0..c {
                        acc += w[o * c + i] * h[i];
                    }
                    z[o] = acc;
                }
            }
            let mut act = [0f32; MAX_C];
            for i in 0..c {
                let v = z[i];
                let v = if v > 0.0 { v } else { ly.slope * v };
                act[i] = v;
                hs[i] += v;
            }
            for o in 0..c {
                let mut acc = a[o] + ly.l1_b[o];
                for i in 0..c {
                    acc += ly.l1_w[o * c + i] * act[i];
                }
                a[o] = acc;
            }
        }
        let pos = self.t & self.hmask;
        self.head[pos * c..pos * c + c].copy_from_slice(&hs[..c]);
        let mut y = m.head_b;
        for j in 0..m.head_k {
            let f = self.t.wrapping_sub(m.head_k - 1 - j) & self.hmask;
            for i in 0..c {
                y += m.head_w[j * c + i] * self.head[f * c + i];
            }
        }
        self.t += 1;
        m.head_scale * y
    }
}

// ───────────────────────────── the training signal ─────────────────────────────

/// Sweeps, bass tones and pink noise at several levels: open-stomp-lib's `optimise::test_signal` (the signal
/// tools/namlight.py builds is the same kind), as f32.
pub fn training_signal() -> Vec<f32> {
    open_stomp::nam::optimise::test_signal().x.iter().map(|&v| v as f32).collect()
}

// ───────────────────────────── the Light model ─────────────────────────────

/// A fitted Light model, before quantisation.
#[derive(Clone, Debug, PartialEq)]
pub struct Light {
    pub g1: Vec<f32>,
    pub g2: Vec<f32>,
    /// The curve's SEGMENTS + 1 values at −R..R, evenly spaced.
    pub v: Vec<f32>,
    pub b: f32,
}

/// The float type the fit runs in (f32; the gradient check runs it in f64).
trait Real: FftNum + Float {}
impl<T: FftNum + Float> Real for T {}

fn cst<T: Real>(v: f64) -> T {
    T::from_f64(v).unwrap()
}

/// Where `u` falls on the curve: its segment, the fraction into it, and whether it is inside −R..R (outside, the curve
/// is flat: no slope).
#[inline]
fn locate<T: Real>(u: T) -> (usize, T, bool) {
    let r = cst::<T>(RANGE);
    let h = cst::<T>(2.0 * RANGE / SEGMENTS as f64);
    let inside = u >= -r && u <= r;
    let uc = u.max(-r).min(r);
    let i = ((uc + r) / h).floor().to_usize().unwrap_or(0).min(SEGMENTS - 1);
    let fr = (uc - (cst::<T>(i as f64) * h - r)) / h;
    (i, fr, inside)
}

/// The parameters in one vector (Adam's view): g1 | g2 | v | b.
struct Layout {
    taps: usize,
}

impl Layout {
    fn len(&self) -> usize {
        2 * self.taps + SEGMENTS + 2
    }
    fn g1<'a, T>(&self, p: &'a [T]) -> &'a [T] {
        &p[..self.taps]
    }
    fn g2<'a, T>(&self, p: &'a [T]) -> &'a [T] {
        &p[self.taps..2 * self.taps]
    }
    fn v<'a, T>(&self, p: &'a [T]) -> &'a [T] {
        &p[2 * self.taps..2 * self.taps + SEGMENTS + 1]
    }
    fn b(&self) -> usize {
        2 * self.taps + SEGMENTS + 1
    }
}

struct Stft<T: Real> {
    n: usize,
    fwd: Arc<dyn Fft<T>>,
    inv: Arc<dyn Fft<T>>,
    win: Vec<T>,
}

/// The FFTs a segment's gradient needs: its convolutions (size `n`, past input + taps) and the STFTs.
struct Plans<T: Real> {
    n: usize,
    fwd: Arc<dyn Fft<T>>,
    inv: Arc<dyn Fft<T>>,
    stfts: Vec<Stft<T>>,
    scratch: usize,
}

impl<T: Real> Plans<T> {
    fn new(len: usize, taps: usize) -> Plans<T> {
        let mut pl = FftPlanner::new();
        let n = (len + taps - 1).next_power_of_two();
        let (fwd, inv) = (pl.plan_fft_forward(n), pl.plan_fft_inverse(n));
        let mut scratch = fwd.get_inplace_scratch_len().max(inv.get_inplace_scratch_len());
        let stfts: Vec<Stft<T>> = STFT_SIZES
            .iter()
            .map(|&n| {
                let (fwd, inv) = (pl.plan_fft_forward(n), pl.plan_fft_inverse(n));
                scratch = scratch.max(fwd.get_inplace_scratch_len()).max(inv.get_inplace_scratch_len());
                // periodic Hann (torch.hann_window)
                let win = (0..n).map(|m| cst::<T>(0.5 - 0.5 * (std::f64::consts::TAU * m as f64 / n as f64).cos())).collect();
                Stft { n, fwd, inv, win }
            })
            .collect();
        Plans { n, fwd, inv, stfts, scratch }
    }
}

/// What every segment of a step shares: the parameters, the filters' spectra, f(b), the loss's scales.
struct Step<'a, T: Real> {
    lay: &'a Layout,
    p: &'a [T],
    g1f: Vec<Complex<T>>,
    g2f: Vec<Complex<T>>,
    /// f(b): its segment, fraction and slope.
    fb: T,
    b_at: (usize, T),
    b_slope: T,
    /// 1 / (Σ t² over the batch + 1e-12).
    inv_d: T,
    /// Per STFT size: SPEC_WEIGHT / (batch × bins × frames).
    coef: Vec<T>,
    /// Work out the loss value too (logs: only now and then).
    report: bool,
}

/// One segment's gradient (in [`Layout`] order) and its part of the loss.
struct SegGrad<T> {
    g: Vec<T>,
    esr: f64,
    spec: f64,
}

struct Scratch<T: Real> {
    xf: Vec<Complex<T>>,
    zf: Vec<Complex<T>>,
    a: Vec<Complex<T>>,
    fft: Vec<Complex<T>>,
    z: Vec<T>,
    slope: Vec<T>,
    at: Vec<(u8, T)>,
    dy: Vec<T>,
    sb: Vec<Complex<T>>,
    ga: Vec<Complex<T>>,
    gb: Vec<Complex<T>>,
    dpad: Vec<T>,
}

impl<T: Real> Default for Scratch<T> {
    fn default() -> Self {
        Scratch {
            xf: Vec::new(),
            zf: Vec::new(),
            a: Vec::new(),
            fft: Vec::new(),
            z: Vec::new(),
            slope: Vec::new(),
            at: Vec::new(),
            dy: Vec::new(),
            sb: Vec::new(),
            ga: Vec::new(),
            gb: Vec::new(),
            dpad: Vec::new(),
        }
    }
}

fn load<T: Real>(dst: &mut Vec<Complex<T>>, n: usize, src: impl Iterator<Item = T>) {
    dst.clear();
    dst.extend(src.map(|v| Complex::new(v, T::zero())));
    dst.resize(n, Complex::new(T::zero(), T::zero()));
}

/// The loss's gradient for one segment: `x` is the input with `warm` samples before the `t.len()` the loss sees.
///
/// Forward: u = G1 ⊛ x, w = u + b, z = f(w) − f(b), y = G2 ⊛ z (FFT convolutions, linear, cut to x.len()). Backward:
/// dL/dy from the ESR and the STFTs; dz and dG2 are correlations of dy with G2 and z (one inverse FFT for both, real and
/// imaginary parts); through the curve to du, dv and db; dG1 is the correlation of du with x.
fn seg_grad<T: Real>(pl: &Plans<T>, st: &Step<T>, s: &mut Scratch<T>, x: &[T], t: &[T]) -> SegGrad<T> {
    let (n, l, taps) = (pl.n, x.len(), st.lay.taps);
    let warm = l - t.len();
    let ninv = T::one() / cst::<T>(n as f64);
    let v = st.lay.v(st.p);
    let b = st.p[st.lay.b()];
    let zero = Complex::new(T::zero(), T::zero());
    s.fft.resize(pl.scratch, zero);

    // u = G1 ⊛ x
    load(&mut s.xf, n, x.iter().copied());
    pl.fwd.process_with_scratch(&mut s.xf, &mut s.fft);
    s.a.clear();
    s.a.extend(s.xf.iter().zip(&st.g1f).map(|(a, b)| a * b));
    pl.inv.process_with_scratch(&mut s.a, &mut s.fft);
    // z = f(u + b) − f(b)
    s.z.clear();
    s.slope.clear();
    s.at.clear();
    let h = cst::<T>(2.0 * RANGE / SEGMENTS as f64);
    for c in &s.a[..l] {
        let (i, fr, inside) = locate(c.re * ninv + b);
        s.z.push(v[i] + (v[i + 1] - v[i]) * fr - st.fb);
        s.slope.push(if inside { (v[i + 1] - v[i]) / h } else { T::zero() });
        s.at.push((i as u8, fr));
    }
    // y = G2 ⊛ z
    load(&mut s.zf, n, s.z.iter().copied());
    pl.fwd.process_with_scratch(&mut s.zf, &mut s.fft);
    s.a.clear();
    s.a.extend(s.zf.iter().zip(&st.g2f).map(|(a, b)| a * b));
    pl.inv.process_with_scratch(&mut s.a, &mut s.fft);

    // the ESR: dL/dy = 2 (y − t) / D
    s.dy.clear();
    s.dy.resize(l, T::zero());
    let mut esr = 0f64;
    let two_d = cst::<T>(2.0) * st.inv_d;
    let y: Vec<T> = s.a[warm..l].iter().map(|c| c.re * ninv).collect();
    for (j, (&yv, &tv)) in y.iter().zip(t).enumerate() {
        let e = yv - tv;
        esr += (e * e).to_f64().unwrap();
        s.dy[warm + j] = two_d * e;
    }
    // the STFTs
    let mut spec = 0f64;
    let mut dy = std::mem::take(&mut s.dy);
    for (sp, &coef) in pl.stfts.iter().zip(&st.coef) {
        spec += stft_grad(sp, &y, t, &mut dy[warm..], coef, st.report, s);
    }
    s.dy = dy;

    // dz = dy ⋆ G2 (real part), dG2 = dy ⋆ z (imaginary part)
    load(&mut s.a, n, s.dy.iter().copied());
    pl.fwd.process_with_scratch(&mut s.a, &mut s.fft);
    for (k, c) in s.a.iter_mut().enumerate() {
        let d = *c;
        let p = d * st.g2f[k].conj();
        let q = d * s.zf[k].conj();
        *c = Complex::new(p.re - q.im, p.im + q.re);
    }
    pl.inv.process_with_scratch(&mut s.a, &mut s.fft);
    let mut g = vec![T::zero(); st.lay.len()];
    let (gv0, gb) = (2 * taps, st.lay.b());
    for k in 0..taps {
        g[taps + k] = s.a[k].im * ninv;
    }
    // through the curve: du, dv, db; and the −f(b)
    let mut sum_dz = T::zero();
    let mut db = T::zero();
    for m in 0..l {
        let dz = s.a[m].re * ninv;
        sum_dz = sum_dz + dz;
        let (i, fr) = s.at[m];
        let i = i as usize;
        g[gv0 + i] = g[gv0 + i] + dz * (T::one() - fr);
        g[gv0 + i + 1] = g[gv0 + i + 1] + dz * fr;
        let du = dz * s.slope[m];
        db = db + du;
        s.dy[m] = du; // (dy is done with: du in its place)
    }
    let (ib, fbr) = st.b_at;
    g[gv0 + ib] = g[gv0 + ib] - sum_dz * (T::one() - fbr);
    g[gv0 + ib + 1] = g[gv0 + ib + 1] - sum_dz * fbr;
    g[gb] = db - sum_dz * st.b_slope;
    // dG1 = du ⋆ x
    load(&mut s.a, n, s.dy.iter().copied());
    pl.fwd.process_with_scratch(&mut s.a, &mut s.fft);
    for (c, xf) in s.a.iter_mut().zip(&s.xf) {
        *c = *c * xf.conj();
    }
    pl.inv.process_with_scratch(&mut s.a, &mut s.fft);
    for (gk, a) in g[..taps].iter_mut().zip(&s.a) {
        *gk = a.re * ninv;
    }
    SegGrad { g, esr, spec }
}

/// One STFT size's part of the loss (mean |log(|Y| + ε) − log(|T| + ε)| × `coef`'s scale) and its gradient, added to
/// `dy`. As torch.stft: centred (reflect padding n/2), hop n/4, periodic Hann, one-sided. Each frame's Y and T come from
/// one complex FFT (y + i·t); the gradient of two frames from one inverse FFT.
fn stft_grad<T: Real>(sp: &Stft<T>, y: &[T], t: &[T], dy: &mut [T], coef: T, report: bool, s: &mut Scratch<T>) -> f64 {
    let (n, sl) = (sp.n, y.len());
    let (hop, pad, half) = (n / 4, n / 2, n / 2);
    let frames = 1 + sl / hop;
    let refl = |j: usize| -> usize {
        let i = j as isize - pad as isize;
        if i < 0 {
            (-i) as usize
        } else if i as usize >= sl {
            2 * (sl - 1) - i as usize
        } else {
            i as usize
        }
    };
    let zero = Complex::new(T::zero(), T::zero());
    s.dpad.clear();
    s.dpad.resize(sl + 2 * pad, T::zero());
    let eps = cst::<T>(LOG_EPS);
    let two = cst::<T>(2.0);
    let mut loss = 0f64;
    // the gradient (dL/dRe + i dL/dIm) of a frame's bins 0..=n/2
    let mut frame = |f: usize, g: &mut Vec<Complex<T>>, sb: &mut Vec<Complex<T>>, fft: &mut Vec<Complex<T>>| {
        sb.clear();
        sb.extend((0..n).map(|m| {
            let j = refl(f * hop + m);
            Complex::new(sp.win[m] * y[j], sp.win[m] * t[j])
        }));
        sp.fwd.process_with_scratch(sb, fft);
        g.clear();
        for k in 0..=half {
            let (ck, cn) = (sb[k], sb[(n - k) % n].conj());
            let yk = (ck + cn) / two;
            let tk = ck - cn;
            let tk = Complex::new(tk.im / two, -tk.re / two);
            let (yy, tt) = (yk.norm_sqr(), tk.norm_sqr());
            let ay = yy.sqrt();
            if report {
                let d = (ay.to_f64().unwrap() + LOG_EPS).ln() - (tt.sqrt().to_f64().unwrap() + LOG_EPS).ln();
                loss += d.abs() * coef.to_f64().unwrap();
            }
            let sign = if yy > tt { T::one() } else if yy < tt { -T::one() } else { T::zero() };
            g.push(if ay > T::zero() { yk * (coef * sign / ((ay + eps) * ay)) } else { zero });
        }
    };
    let mut f = 0;
    while f < frames {
        let mut ga = std::mem::take(&mut s.ga);
        let mut gb = std::mem::take(&mut s.gb);
        frame(f, &mut ga, &mut s.sb, &mut s.fft);
        let pair = f + 1 < frames;
        if pair {
            frame(f + 1, &mut gb, &mut s.sb, &mut s.fft);
        } else {
            gb.clear();
            gb.resize(half + 1, zero);
        }
        // the Hermitian spectra whose inverse FFT gives each frame's gradient, packed as Ha + i·Hb
        let herm = |g: &[Complex<T>], k: usize| -> Complex<T> {
            if k == 0 || k == half {
                Complex::new(g[k].re, T::zero())
            } else if k < half {
                g[k] / two
            } else {
                g[n - k].conj() / two
            }
        };
        s.sb.clear();
        s.sb.extend((0..n).map(|k| {
            let (a, b) = (herm(&ga, k), herm(&gb, k));
            Complex::new(a.re - b.im, a.im + b.re)
        }));
        sp.inv.process_with_scratch(&mut s.sb, &mut s.fft);
        for m in 0..n {
            s.dpad[f * hop + m] = s.dpad[f * hop + m] + sp.win[m] * s.sb[m].re;
            if pair {
                s.dpad[(f + 1) * hop + m] = s.dpad[(f + 1) * hop + m] + sp.win[m] * s.sb[m].im;
            }
        }
        s.ga = ga;
        s.gb = gb;
        f += 2;
    }
    for (j, &d) in s.dpad.iter().enumerate() {
        let i = refl(j);
        dy[i] = dy[i] + d;
    }
    loss
}

/// How the fit runs (tools/namlight.py `fit`).
#[derive(Clone, Debug)]
pub struct FitOptions {
    pub steps: usize,
    pub batch: usize,
    /// Samples per segment the loss sees, and the warm-up before them it doesn't.
    pub seg: usize,
    pub warm: usize,
    pub lr: f64,
    pub seed: u64,
    pub taps: usize,
}

impl Default for FitOptions {
    fn default() -> Self {
        FitOptions { steps: 1500, batch: 16, seg: 24000, warm: 1024, lr: 2e-3, seed: 1, taps: TAPS }
    }
}

/// xorshift64*: the segments' positions.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        ((self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 11) as f64 / (1u64 << 53) as f64 * n as f64) as usize % n.max(1)
    }
}

/// The starting point: G1 = 0.5 δ, G2 = δ, the curve tanh, b = 0.
fn init<T: Real>(lay: &Layout) -> Vec<T> {
    let mut p = vec![T::zero(); lay.len()];
    p[0] = cst(0.5);
    p[lay.taps] = T::one();
    for i in 0..=SEGMENTS {
        p[2 * lay.taps + i] = cst((-RANGE + i as f64 * 2.0 * RANGE / SEGMENTS as f64).tanh());
    }
    p
}

/// The spectrum (size `n`) of taps `g`.
fn spectrum<T: Real>(pl: &Plans<T>, g: &[T]) -> Vec<Complex<T>> {
    let mut v = Vec::new();
    load(&mut v, pl.n, g.iter().copied());
    pl.fwd.process(&mut v);
    v
}

/// The loss (ESR + spectral) and its gradient over the segments starting at `starts` (where the loss starts).
#[allow(clippy::too_many_arguments)]
fn batch_grad<T: Real>(
    pl: &Plans<T>,
    lay: &Layout,
    p: &[T],
    x: &[T],
    t: &[T],
    starts: &[usize],
    o: &FitOptions,
    scratches: &mut [Scratch<T>],
    report: bool,
) -> (Vec<f64>, f64, f64) {
    let v = lay.v(p);
    let b = p[lay.b()];
    let (ib, fbr, inside) = locate(b);
    let h = cst::<T>(2.0 * RANGE / SEGMENTS as f64);
    let d: f64 = starts.iter().map(|&i| t[i..i + o.seg].iter().map(|&a| (a * a).to_f64().unwrap()).sum::<f64>()).sum::<f64>() + 1e-12;
    let coef = pl
        .stfts
        .iter()
        .map(|sp| cst::<T>(SPEC_WEIGHT / (starts.len() * (sp.n / 2 + 1) * (1 + o.seg / (sp.n / 4))) as f64))
        .collect();
    let st = Step {
        lay,
        p,
        g1f: spectrum(pl, lay.g1(p)),
        g2f: spectrum(pl, lay.g2(p)),
        fb: v[ib] + (v[ib + 1] - v[ib]) * fbr,
        b_at: (ib, fbr),
        b_slope: if inside { (v[ib + 1] - v[ib]) / h } else { T::zero() },
        inv_d: cst(1.0 / d),
        coef,
        report,
    };
    let nt = scratches.len();
    let mut parts: Vec<(usize, SegGrad<T>)> = std::thread::scope(|s| {
        let handles: Vec<_> = scratches
            .iter_mut()
            .enumerate()
            .map(|(ti, sc)| {
                let st = &st;
                s.spawn(move || {
                    (ti..starts.len())
                        .step_by(nt)
                        .map(|k| {
                            let i = starts[k];
                            (k, seg_grad(pl, st, sc, &x[i - o.warm..i + o.seg], &t[i..i + o.seg]))
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        handles.into_iter().flat_map(|h| h.join().expect("light fit thread")).collect()
    });
    // (summed in segment order: the same result on any number of threads)
    parts.sort_by_key(|(k, _)| *k);
    let mut g = vec![0f64; lay.len()];
    let (mut esr, mut spec) = (0.0, 0.0);
    for (_, sg) in parts {
        g.iter_mut().zip(&sg.g).for_each(|(a, b)| *a += b.to_f64().unwrap());
        esr += sg.esr;
        spec += sg.spec;
    }
    (g, esr / d, spec)
}

/// Adam (β 0.9 / 0.999, ε 1e-8) with the learning rate on a cosine from `lr` to 0, as torch's Adam + CosineAnnealingLR.
fn fit_t<T: Real>(x: &[T], t: &[T], o: &FitOptions, progress: &mut dyn FnMut(usize, Option<(f64, f64)>), cancel: &AtomicBool) -> Option<Vec<T>> {
    let lay = Layout { taps: o.taps };
    let span = o.warm + o.seg;
    assert!(x.len() == t.len() && x.len() > span, "the training signal is shorter than a segment");
    let pl = Plans::<T>::new(span, o.taps);
    let mut p = init::<T>(&lay);
    let (mut m, mut v) = (vec![0f64; lay.len()], vec![0f64; lay.len()]);
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15 ^ o.seed);
    let mut scratches: Vec<Scratch<T>> = (0..threads(o.batch)).map(|_| Scratch::default()).collect();
    let (b1, b2) = (0.9f64, 0.999f64);
    for step in 0..o.steps {
        if cancel.load(Ordering::SeqCst) {
            return None;
        }
        let starts: Vec<usize> = (0..o.batch).map(|_| o.warm + rng.below(x.len() - o.seg - o.warm)).collect();
        let report = step % 250 == 0 || step + 1 == o.steps;
        let (g, esr, spec) = batch_grad(&pl, &lay, &p, x, t, &starts, o, &mut scratches, report);
        let lr = 0.5 * o.lr * (1.0 + (std::f64::consts::PI * step as f64 / o.steps as f64).cos());
        let k = (step + 1) as i32;
        let (c1, c2) = (1.0 - b1.powi(k), 1.0 - b2.powi(k));
        for i in 0..p.len() {
            m[i] = b1 * m[i] + (1.0 - b1) * g[i];
            v[i] = b2 * v[i] + (1.0 - b2) * g[i] * g[i];
            let d = lr * (m[i] / c1) / ((v[i] / c2).sqrt() + 1e-8);
            p[i] = p[i] - cst::<T>(d);
        }
        progress(step + 1, report.then_some((esr + spec, esr)));
    }
    Some(p)
}

/// Fit a Light model so that it plays `x` as the model plays it (`t`). None: cancelled.
pub fn fit(x: &[f32], t: &[f32], o: &FitOptions, progress: &mut dyn FnMut(usize, Option<(f64, f64)>), cancel: &AtomicBool) -> Option<Light> {
    let p = fit_t::<f32>(x, t, o, progress, cancel)?;
    let lay = Layout { taps: o.taps };
    let mut l = Light { g1: lay.g1(&p).to_vec(), g2: lay.g2(&p).to_vec(), v: lay.v(&p).to_vec(), b: p[lay.b()] };
    if let Some(g2) = refit_g2(x, t, &l) {
        l.g2 = g2;
    }
    Some(l)
}

// ───────────────────────────── the whole signal, in f64 ─────────────────────────────

/// `x` through the FIR `h`, cut to x.len() (overlap-add).
fn fir(x: &[f64], h: &[f64]) -> Vec<f64> {
    let n = (4 * h.len()).next_power_of_two().max(4096);
    let m = n - h.len() + 1;
    let mut pl = FftPlanner::<f64>::new();
    let (fwd, inv) = (pl.plan_fft_forward(n), pl.plan_fft_inverse(n));
    let mut hf = Vec::new();
    load(&mut hf, n, h.iter().copied());
    fwd.process(&mut hf);
    let mut out = vec![0f64; x.len()];
    let mut buf = Vec::new();
    for s in (0..x.len()).step_by(m) {
        let e = (s + m).min(x.len());
        load(&mut buf, n, x[s..e].iter().copied());
        fwd.process(&mut buf);
        buf.iter_mut().zip(&hf).for_each(|(a, b)| *a *= b);
        inv.process(&mut buf);
        for (k, c) in buf.iter().enumerate().take((e - s + h.len() - 1).min(x.len() - s)) {
            out[s + k] += c.re / n as f64;
        }
    }
    out
}

/// The curve's input-to-output map of a Light model, f(u + b) − f(b) (f64).
fn shaper(l: &Light) -> impl Fn(f64) -> f64 + '_ {
    let f = move |u: f64| {
        let (i, fr, _) = locate(u);
        l.v[i] as f64 + (l.v[i + 1] as f64 - l.v[i] as f64) * fr
    };
    let fb = f(l.b as f64);
    move |u| f(u + l.b as f64) - fb
}

/// Cross-correlations `out[k] = Σ a[n] c[n − k]` for k < lags, blockwise with FFTs (accumulated in frequency).
fn xcorr(a: &[f64], c: &[f64], lags: usize) -> Vec<f64> {
    let n = (8 * lags).next_power_of_two().max(8192);
    let m = n - lags;
    let mut pl = FftPlanner::<f64>::new();
    let (fwd, inv) = (pl.plan_fft_forward(n), pl.plan_fft_inverse(n));
    let mut acc = vec![Complex::new(0.0, 0.0); n];
    let (mut fa, mut fc) = (Vec::new(), Vec::new());
    for s in (0..a.len()).step_by(m) {
        let e = (s + m).min(a.len());
        load(&mut fa, n, a[s..e].iter().copied());
        // c from s − (lags − 1): corr[j] = Σ a[s + i] c[s + i − (lags − 1) + j], j = lags − 1 − k
        load(&mut fc, n, (0..m + lags - 1).map(|i| (s + i).checked_sub(lags - 1).and_then(|q| c.get(q)).copied().unwrap_or(0.0)));
        fwd.process(&mut fa);
        fwd.process(&mut fc);
        acc.iter_mut().zip(fa.iter().zip(&fc)).for_each(|(s, (a, c))| *s += a.conj() * c);
    }
    inv.process(&mut acc);
    (0..lags).map(|k| acc[lags - 1 - k].re / n as f64).collect()
}

/// Solve the symmetric Toeplitz system T(r) h = y (Levinson recursion).
fn levinson(r: &[f64], y: &[f64]) -> Option<Vec<f64>> {
    let n = r.len();
    if r[0].is_nan() || r[0] <= 0.0 {
        return None;
    }
    let mut f = vec![1.0 / r[0]];
    let mut x = vec![y[0] / r[0]];
    for k in 1..n {
        let ef: f64 = (0..k).map(|i| r[k - i] * f[i]).sum();
        let den = 1.0 - ef * ef;
        if !den.is_finite() || den.abs() < 1e-300 {
            return None;
        }
        let nf: Vec<f64> = (0..=k)
            .map(|i| {
                let fi = if i < k { f[i] } else { 0.0 };
                let bi = if i >= 1 { f[k - i] } else { 0.0 };
                (fi - ef * bi) / den
            })
            .collect();
        let ex: f64 = (0..k).map(|i| r[k - i] * x[i]).sum();
        x.push(0.0);
        for i in 0..=k {
            x[i] += (y[k] - ex) * nf[k - i];
        }
        f = nf;
    }
    x.iter().all(|v| v.is_finite()).then_some(x)
}

/// G2 by least squares on the whole signal (the output is linear in it): the Toeplitz normal equations, as
/// namlight.py; Some(it) only if it is closer than the fitted G2.
fn refit_g2(x: &[f32], t: &[f32], l: &Light) -> Option<Vec<f32>> {
    let xd: Vec<f64> = x.iter().map(|&v| v as f64).collect();
    let td: Vec<f64> = t.iter().map(|&v| v as f64).collect();
    let g1: Vec<f64> = l.g1.iter().map(|&v| v as f64).collect();
    let f = shaper(l);
    let z: Vec<f64> = fir(&xd, &g1).into_iter().map(f).collect();
    let taps = l.g2.len();
    let mut r = xcorr(&z, &z, taps);
    let p = xcorr(&td, &z, taps);
    r[0] *= 1.0 + 1e-6;
    let h = levinson(&r, &p)?;
    let err = |g: &[f64]| fir(&z, g).iter().zip(&td).map(|(a, b)| (a - b) * (a - b)).sum::<f64>();
    let old: Vec<f64> = l.g2.iter().map(|&v| v as f64).collect();
    (err(&h) < err(&old)).then(|| h.iter().map(|&v| v as f32).collect())
}

// ───────────────────────────── the blob ─────────────────────────────

/// int16 taps and their scale (max |g| / 32767; round half to even, as numpy).
fn q16(g: &[f32]) -> (Vec<i16>, f32) {
    let m = g.iter().fold(0f32, |a, &v| a.max(v.abs())) as f64 / 32767.0;
    let s = if m > 0.0 { m } else { 1.0 };
    (g.iter().map(|&v| (v as f64 / s).round_ties_even().clamp(-32767.0, 32767.0) as i16).collect(), s as f32)
}

/// The OSLT blob (nam_light.h), little-endian: "OSLT", u32 version 1, u32 length, u32 CRC-32 of bytes 16.., u32 the
/// model payload's CRC, u16 n1, u16 n2, f32 s1, f32 s2, f32 R, f32 b, u32 K, f32 v[K + 1], i16 g1[n1], i16 g2[n2].
pub fn blob(model_crc: u32, l: &Light) -> Vec<u8> {
    let (q1, s1) = q16(&l.g1);
    let (q2, s2) = q16(&l.g2);
    let mut body = Vec::new();
    body.extend_from_slice(&model_crc.to_le_bytes());
    body.extend_from_slice(&(q1.len() as u16).to_le_bytes());
    body.extend_from_slice(&(q2.len() as u16).to_le_bytes());
    for f in [s1, s2, RANGE as f32, l.b] {
        body.extend_from_slice(&f.to_le_bytes());
    }
    body.extend_from_slice(&((l.v.len() - 1) as u32).to_le_bytes());
    for f in &l.v {
        body.extend_from_slice(&f.to_le_bytes());
    }
    for q in q1.iter().chain(&q2) {
        body.extend_from_slice(&q.to_le_bytes());
    }
    let mut out = b"OSLT".to_vec();
    out.extend_from_slice(&1u32.to_le_bytes());
    out.extend_from_slice(&(16 + body.len() as u32).to_le_bytes());
    out.extend_from_slice(&crc32(&body).to_le_bytes());
    out.extend_from_slice(&body);
    assert!(out.len() <= LIGHT_MAX);
    out
}

/// The pedal's checks (light_try's CRC, then light_validate): Ok, or light_validate's code (−1 not OSLT v1, −2 length,
/// −3 another model, −4 sizes, −5 length vs sizes, −6 not finite; −7: the CRC).
pub fn validate(blob: &[u8], model_crc: u32) -> Result<(), i32> {
    let p = blob;
    if p.len() < 48 || &p[..4] != b"OSLT" || rd32(p, 4) != 1 {
        return Err(-1);
    }
    let n = rd32(p, 8) as usize;
    if n > p.len() || !(16..=LIGHT_MAX).contains(&n) {
        return Err(-2);
    }
    if crc32(&p[16..n]) != rd32(p, 12) {
        return Err(-7);
    }
    if rd32(p, 16) != model_crc {
        return Err(-3);
    }
    let (n1, n2, k) = (u16::from_le_bytes([p[20], p[21]]) as usize, u16::from_le_bytes([p[22], p[23]]) as usize, rd32(p, 40) as usize);
    if !(1..=TAPS).contains(&n1) || !(1..=TAPS).contains(&n2) || !(1..=SEGMENTS).contains(&k) {
        return Err(-4);
    }
    if 44 + 4 * (k + 1) + 2 * (n1 + n2) != n {
        return Err(-5);
    }
    let finite = |f: f32| f > -1e30 && f < 1e30;   // (light_validate's f == f && ...: false for NaN either way)
    let (s1, s2, r, b) = (rdf(p, 24), rdf(p, 28), rdf(p, 32), rdf(p, 36));
    if !finite(s1) || !finite(s2) || !finite(b) || !(r > 1e-6 && r < 1e6) || (0..=k).any(|i| !finite(rdf(p, 44 + 4 * i))) {
        return Err(-6);
    }
    Ok(())
}

/// From the blob's first [`HEAD`] bytes (as read from the slot): Light data for the model whose payload CRC is
/// `model_crc`? (The CRC of the rest is the pedal's to check when it loads it.)
pub fn has_light(head: &[u8], model_crc: u32) -> bool {
    if head.len() < HEAD || &head[..4] != b"OSLT" || rd32(head, 4) != 1 || rd32(head, 16) != model_crc {
        return false;
    }
    let n = rd32(head, 8) as usize;
    let (n1, n2, k) = (u16::from_le_bytes([head[20], head[21]]) as usize, u16::from_le_bytes([head[22], head[23]]) as usize, rd32(head, 40) as usize);
    (1..=TAPS).contains(&n1) && (1..=TAPS).contains(&n2) && (1..=SEGMENTS).contains(&k) && n <= LIGHT_MAX && 44 + 4 * (k + 1) + 2 * (n1 + n2) == n
}

/// What the pedal's Light plays for `x` with this blob (its own model CRC taken as the slot's), up to rounding: int16
/// taps × scale in f32, the curve as nam_light.cpp `curve`, the convolutions in f64.
pub fn render_light(blob: &[u8], x: &[f32]) -> Option<Vec<f32>> {
    validate(blob, rd32(blob, 16)).ok()?;
    let p = blob;
    let (n1, n2, k) = (u16::from_le_bytes([p[20], p[21]]) as usize, u16::from_le_bytes([p[22], p[23]]) as usize, rd32(p, 40) as usize);
    let (s1, s2, r, b) = (rdf(p, 24), rdf(p, 28), rdf(p, 32), rdf(p, 36));
    let cv: Vec<f32> = (0..=k).map(|i| rdf(p, 44 + 4 * i)).collect();
    let q = 44 + 4 * (k + 1);
    let tap = |i: usize, s: f32| (i16::from_le_bytes([p[q + 2 * i], p[q + 2 * i + 1]]) as f32 * s) as f64;
    let g1: Vec<f64> = (0..n1).map(|i| tap(i, s1)).collect();
    let g2: Vec<f64> = (0..n2).map(|i| tap(n1 + i, s2)).collect();
    let (lo, kscale) = (-r, k as f32 / (2.0 * r));
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    let curve = |u: f32| {
        let t = (u - lo) * kscale;
        if !(t > 0.0) {
            return cv[0];
        }
        if t >= k as f32 {
            return cv[k];
        }
        let i = t as usize;
        let fr = t - i as f32;
        cv[i] + (cv[i + 1] - cv[i]) * fr
    };
    let fb = curve(b);
    let xd: Vec<f64> = x.iter().map(|&v| v as f64).collect();
    let z: Vec<f64> = fir(&xd, &g1).into_iter().map(|u| (curve(u as f32 + b) - fb) as f64).collect();
    Some(fir(&z, &g2).into_iter().map(|v| v as f32).collect())
}

/// 10·log10 of the error-to-signal ratio of `y` against `t` (dB; lower is closer).
pub fn null_db(y: &[f32], t: &[f32]) -> f64 {
    let (mut e, mut s) = (0f64, 0f64);
    for (&a, &b) in y.iter().zip(t) {
        e += (a as f64 - b as f64).powi(2);
        s += (b as f64).powi(2);
    }
    10.0 * (e / s.max(1e-30)).log10()
}

// ───────────────────────────── one model ─────────────────────────────

/// What making Light data is doing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stage {
    /// Playing the training signal through the model (Native).
    Native,
    Fit { step: usize, steps: usize },
    /// The least-squares G2 and the blob.
    Finish,
}

#[derive(Clone, Debug, Default)]
pub struct Options {
    pub fit: FitOptions,
    /// The training signal; None: [`training_signal`].
    pub signal: Option<Vec<f32>>,
}

/// Light data made for a model.
pub struct Made {
    pub blob: Vec<u8>,
    /// How far Light is from the model on the training signal (dB).
    pub null_db: f64,
}

/// Make the Light data for a slot's model (its osnam payload). Ok(None): cancelled.
pub fn make(payload: &[u8], o: &Options, progress: &mut dyn FnMut(Stage), cancel: &AtomicBool) -> Result<Option<Made>, String> {
    let model = Native::parse(payload)?;
    progress(Stage::Native);
    let x = o.signal.clone().unwrap_or_else(training_signal);
    let t = model.render(&x);
    if !t.iter().all(|v| v.is_finite()) || t.iter().all(|&v| v == 0.0) {
        return Err("the model plays nothing usable on the training signal".into());
    }
    let steps = o.fit.steps;
    let Some(l) = fit(&x, &t, &o.fit, &mut |step, _| progress(Stage::Fit { step, steps }), cancel) else { return Ok(None) };
    progress(Stage::Finish);
    if ![&l.g1, &l.g2, &l.v].iter().all(|g| g.iter().all(|v| v.is_finite())) || !l.b.is_finite() {
        return Err("the fit went wrong (values not finite)".into());
    }
    let blob = blob(crc32(payload), &l);
    validate(&blob, crc32(payload)).map_err(|e| format!("the fitted filter failed the pedal's checks ({e})"))?;
    let y = render_light(&blob, &x).ok_or("the fitted filter can't be played")?;
    Ok(Some(Made { null_db: null_db(&y, &t), blob }))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A small osnam model from a fixed seed: C channels, these (kernel, dilation) layers, LeakyReLU slope 0.1.
    pub fn synthetic(c: usize, layers: &[(u32, u32)], head_k: u32, seed: u64) -> Vec<u8> {
        let mut rng = Rng(seed);
        let mut w = |scale: f32| (rng.below(1 << 20) as f32 / (1 << 19) as f32 - 1.0) * scale;
        let mut p = b"OSNM".to_vec();
        for v in [1, c as u32, layers.len() as u32, head_k] {
            p.extend_from_slice(&v.to_le_bytes());
        }
        p.extend_from_slice(&0.8f32.to_le_bytes());
        p.extend_from_slice(&48000f32.to_le_bytes());
        p.resize(60, 0);
        p[28..32].copy_from_slice(b"Test");
        for &(k, d) in layers {
            p.extend_from_slice(&k.to_le_bytes());
            p.extend_from_slice(&d.to_le_bytes());
            p.extend_from_slice(&0.1f32.to_le_bytes());
        }
        let mut ws: Vec<f32> = (0..c).map(|_| w(1.0)).collect();
        for &(k, _) in layers {
            let k = k as usize;
            ws.extend((0..k * c * c).map(|_| w(0.6)));
            ws.extend((0..c).map(|_| w(0.1)));
            ws.extend((0..c).map(|_| w(1.0)));
            ws.extend((0..c * c).map(|_| w(0.6)));
            ws.extend((0..c).map(|_| w(0.1)));
        }
        ws.extend((0..head_k as usize * c).map(|_| w(0.5)));
        ws.push(0.01);
        for v in ws {
            p.extend_from_slice(&v.to_le_bytes());
        }
        p
    }

    /// A model small enough for the tests: 3 channels, 4 layers, about 1.4 KB.
    pub fn small_model() -> Vec<u8> {
        synthetic(3, &[(3, 1), (3, 2), (3, 4), (3, 8)], 2, 7)
    }

    /// A deterministic input: a sine sweep with a little noise, at −12 dBFS.
    pub fn signal(n: usize) -> Vec<f32> {
        let mut rng = Rng(3);
        (0..n)
            .map(|i| {
                let t = i as f64 / 48000.0;
                let s = (std::f64::consts::TAU * (60.0 * t + 400.0 * t * t)).sin();
                (0.25 * s + 0.02 * (rng.below(2000) as f64 / 1000.0 - 1.0)) as f32
            })
            .collect()
    }

    #[test]
    fn osnam_checks_are_the_firmwares() {
        let m = small_model();
        assert!(Native::parse(&m).is_ok());
        assert!(Native::parse(&m[..m.len() - 4]).is_err());
        let mut bad = m.clone();
        bad[0] = b'X';
        assert!(Native::parse(&bad).is_err());
        // a channel count the pedal plays as silence
        assert!(Native::parse(&synthetic(5, &[(3, 1)], 2, 1)).unwrap_err().contains("5 channels"));
        // too large for the pedal's history
        assert!(Native::parse(&synthetic(8, &[(64, 4096)], 2, 1)).is_err());
        assert_eq!(Native::parse(&m).unwrap().rf(), 1 + 2 * (1 + 2 + 4 + 8) + 1);
    }

    /// The firmware's harness (harness/build/nam_run, block 32) on `small_model()` and `signal(4000)`: these samples,
    /// bit for bit.
    const NAM_RUN: [(usize, u32); 8] =
        [(0, 1007086460), (1, 3164973887), (7, 1009768686), (100, 3199047518), (1000, 3196241143), (2047, 3205758359), (3000, 3204892196), (3999, 3178152106)];

    #[test]
    fn native_matches_the_firmware_bit_for_bit() {
        let m = Native::parse(&small_model()).unwrap();
        let x = signal(4000);
        let y = m.render(&x);
        // one piece (as the firmware runs it) and many pieces agree exactly
        let mut r = Run::new(&m);
        for _ in 0..m.rf() {
            r.step(0.0);
        }
        let seq: Vec<f32> = x.iter().map(|&v| r.step(v)).collect();
        assert!(seq.iter().zip(&y).all(|(a, b)| a.to_bits() == b.to_bits()));
        for (i, bits) in NAM_RUN {
            assert_eq!(y[i].to_bits(), bits, "sample {i}: {}", y[i]);
        }
    }

    #[test]
    fn blob_layout_and_the_pedals_checks() {
        let l = Light {
            g1: (0..TAPS).map(|i| (i as f32 * 0.37).sin() * 0.5).collect(),
            g2: (0..TAPS).map(|i| if i == 0 { 1.0 } else { -0.001 * i as f32 }).collect(),
            v: (0..=SEGMENTS).map(|i| ((i as f32 - 32.0) / 8.0).tanh()).collect(),
            b: 0.125,
        };
        let b = blob(0xDEAD_BEEF, &l);
        assert_eq!(b.len(), 16 + 28 + 4 * 65 + 2 * 2 * TAPS);
        assert_eq!(&b[..4], b"OSLT");
        assert_eq!(rd32(&b, 4), 1);
        assert_eq!(rd32(&b, 8) as usize, b.len());
        assert_eq!(rd32(&b, 12), crc32(&b[16..]));
        assert_eq!(rd32(&b, 16), 0xDEAD_BEEF);
        assert_eq!((u16::from_le_bytes([b[20], b[21]]), u16::from_le_bytes([b[22], b[23]])), (TAPS as u16, TAPS as u16));
        assert_eq!((rdf(&b, 32), rdf(&b, 36), rd32(&b, 40)), (4.0, 0.125, 64));
        assert_eq!(rdf(&b, 44), l.v[0]);
        // the largest tap is ±32767, the scale max/32767
        let q = 44 + 4 * 65;
        let g1: Vec<i16> = (0..TAPS).map(|i| i16::from_le_bytes([b[q + 2 * i], b[q + 2 * i + 1]])).collect();
        assert_eq!(g1.iter().map(|v| v.unsigned_abs()).max(), Some(32767));
        let s1 = rdf(&b, 24);
        assert!(g1.iter().zip(&l.g1).all(|(&q, &g)| (q as f32 * s1 - g).abs() <= s1 * 0.5 + 1e-7));
        assert_eq!(i16::from_le_bytes([b[q + 2 * TAPS], b[q + 2 * TAPS + 1]]), 32767);
        assert_eq!(validate(&b, 0xDEAD_BEEF), Ok(()));
        assert!(has_light(&b[..HEAD], 0xDEAD_BEEF));
        // another model, a damaged byte, a broken length
        assert_eq!(validate(&b, 1), Err(-3));
        assert!(!has_light(&b[..HEAD], 1));
        let mut d = b.clone();
        d[100] ^= 1;
        assert_eq!(validate(&d, 0xDEAD_BEEF), Err(-7));
        let mut d = b.clone();
        d[8] += 2;
        assert!(validate(&d, 0xDEAD_BEEF).is_err() && !has_light(&d[..HEAD], 0xDEAD_BEEF));
        // erased flash
        assert!(!has_light(&[0xFF; HEAD], 0xFFFF_FFFF));
        // padded to the sector as written: still valid
        let mut padded = b.clone();
        padded.resize(LIGHT_MAX, 0xFF);
        assert_eq!(validate(&padded, 0xDEAD_BEEF), Ok(()));
    }

    #[test]
    fn levinson_solves_toeplitz() {
        let r = [4.0, 1.0, 0.5, 0.25, 0.1];
        let want = [1.0, -2.0, 0.5, 3.0, -1.0];
        let y: Vec<f64> = (0..5).map(|i| (0..5).map(|j| r[(i as isize - j as isize).unsigned_abs()] * want[j]).sum()).collect();
        let h = levinson(&r, &y).unwrap();
        assert!(h.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-12), "{h:?}");
    }

    #[test]
    fn fir_and_xcorr_match_the_direct_sums() {
        let x: Vec<f64> = signal(20000).iter().map(|&v| v as f64).collect();
        let h: Vec<f64> = (0..37).map(|i| ((i * 7 % 11) as f64 - 5.0) / 9.0).collect();
        let y = fir(&x, &h);
        for n in [0, 5, 36, 4000, 19999] {
            let d: f64 = (0..h.len()).filter(|&k| k <= n).map(|k| h[k] * x[n - k]).sum();
            assert!((y[n] - d).abs() < 1e-9);
        }
        let c = xcorr(&y, &x, 40);
        for k in [0, 1, 39] {
            let d: f64 = (k..x.len()).map(|n| y[n] * x[n - k]).sum();
            assert!((c[k] - d).abs() < 1e-8 * d.abs().max(1.0), "{k}: {} {d}", c[k]);
        }
    }

    /// The hand-written gradient against central differences of the loss, in f64, on a small problem.
    #[test]
    fn gradient_matches_finite_differences() {
        let o = FitOptions { steps: 1, batch: 2, seg: 4200, warm: 64, lr: 0.0, seed: 1, taps: 16 };
        let lay = Layout { taps: o.taps };
        let x: Vec<f64> = signal(12000).iter().map(|&v| v as f64 * 3.0).collect();
        // a target the model can't quite reach: a different curve and filters
        let t: Vec<f64> = {
            let u: Vec<f64> = fir(&x, &[0.7, 0.2, -0.1]);
            let z: Vec<f64> = u.iter().map(|&u| (1.5 * u).tanh() * 0.8 + 0.05 * u * u).collect();
            fir(&z, &[0.9, -0.3, 0.1, 0.05])
        };
        let mut p = init::<f64>(&lay);
        // away from the start's symmetric point (and the curve's knots)
        for (i, v) in p.iter_mut().enumerate() {
            *v += 0.03 * (((i * 37) % 17) as f64 / 17.0 - 0.5);
        }
        p[lay.b()] = 0.0731;
        let pl = Plans::<f64>::new(o.warm + o.seg, o.taps);
        let starts = [o.warm + 100, o.warm + 5003];
        let mut sc: Vec<Scratch<f64>> = (0..2).map(|_| Scratch::default()).collect();
        let (g, _, _) = batch_grad(&pl, &lay, &p, &x, &t, &starts, &o, &mut sc, true);
        let loss = |p: &[f64], sc: &mut Vec<Scratch<f64>>| {
            let (_, esr, spec) = batch_grad(&pl, &lay, p, &x, &t, &starts, &o, sc, true);
            esr + spec
        };
        let probe = [0, 1, 5, 15, 16, 17, 22, 2 * 16 + 20, 2 * 16 + 31, 2 * 16 + 33, lay.b()];
        for &i in &probe {
            // (small: the loss has kinks, where a sample crosses one of the curve's knots, and |·| in the spectral part)
            let h = 1e-8;
            let (mut a, mut b) = (p.clone(), p.clone());
            a[i] += h;
            b[i] -= h;
            let fd = (loss(&a, &mut sc) - loss(&b, &mut sc)) / (2.0 * h);
            assert!((fd - g[i]).abs() <= 2e-5 * fd.abs().max(g[i].abs()) + 1e-7, "parameter {i}: finite differences {fd}, gradient {}", g[i]);
        }
    }

    #[test]
    fn a_short_fit_gets_closer_and_makes_valid_data() {
        let payload = small_model();
        let x = signal(30000);
        let o = Options { fit: FitOptions { steps: 40, batch: 4, seg: 4200, warm: 256, lr: 2e-2, ..FitOptions::default() }, signal: Some(x.clone()) };
        let mut stages = Vec::new();
        let made = make(&payload, &o, &mut |s| stages.push(s), &AtomicBool::new(false)).unwrap().unwrap();
        assert_eq!(stages.first(), Some(&Stage::Native));
        assert_eq!(stages.last(), Some(&Stage::Finish));
        assert!(stages.contains(&Stage::Fit { step: 40, steps: 40 }));
        assert_eq!(validate(&made.blob, crc32(&payload)), Ok(()));
        // closer than the starting point (half the input, the curve tanh) is
        let t = Native::parse(&payload).unwrap().render(&x);
        let lay = Layout { taps: TAPS };
        let p = init::<f32>(&lay);
        let start = Light { g1: lay.g1(&p).to_vec(), g2: lay.g2(&p).to_vec(), v: lay.v(&p).to_vec(), b: 0.0 };
        let before = null_db(&render_light(&blob(crc32(&payload), &start), &x).unwrap(), &t);
        assert!(made.null_db < before - 3.0, "{} vs {before}", made.null_db);
        // cancelled: nothing
        let cancel = AtomicBool::new(true);
        assert!(make(&payload, &o, &mut |_| {}, &cancel).unwrap().is_none());
        // not a model
        assert!(make(b"OSNMxx", &o, &mut |_| {}, &AtomicBool::new(false)).is_err());
    }

    fn f32s(p: &std::path::Path) -> Vec<f32> {
        std::fs::read(p).unwrap().as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect()
    }

    fn write_f32s(p: &std::path::Path, v: &[f32]) {
        std::fs::write(p, v.iter().flat_map(|f| f.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
    }

    /// By hand, against the firmware's harness (harness/build/nam_run, light_run) and tools/namlight.py; not run by
    /// default (use a release build):
    ///
    /// * `LIGHT_FIXTURE=dir`: writes the unit tests' model and input (dir/small.osnam, dir/small.f32);
    /// * `LIGHT_MODEL=m.osnam LIGHT_OUT=dir`: writes dir/train.f32 (the training signal), dir/native.f32 (Native on
    ///   it) and dir/light.oslt (the fitted data), and prints the fit's time and null; with `LIGHT_IN=in.f32` also
    ///   dir/in.native.f32 (Native on that input).
    ///
    /// `cargo test --release light_files -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn light_files() {
        use std::path::PathBuf;
        if let Ok(dir) = std::env::var("LIGHT_FIXTURE") {
            let dir = PathBuf::from(dir);
            std::fs::write(dir.join("small.osnam"), small_model()).unwrap();
            write_f32s(&dir.join("small.f32"), &signal(4000));
            write_f32s(&dir.join("small.native.f32"), &Native::parse(&small_model()).unwrap().render(&signal(4000)));
        }
        let (Ok(model), Ok(out)) = (std::env::var("LIGHT_MODEL"), std::env::var("LIGHT_OUT")) else { return };
        let out = PathBuf::from(out);
        let payload = std::fs::read(&model).unwrap();
        let native = Native::parse(&payload).unwrap();
        if let Ok(inp) = std::env::var("LIGHT_IN") {
            let t0 = std::time::Instant::now();
            let y = native.render(&f32s(std::path::Path::new(&inp)));
            eprintln!("native on {inp}: {:.2} s", t0.elapsed().as_secs_f64());
            write_f32s(&out.join("in.native.f32"), &y);
        }
        let x = training_signal();
        write_f32s(&out.join("train.f32"), &x);
        let t0 = std::time::Instant::now();
        let mut last = t0;
        let made = make(&payload, &Options::default(), &mut |s| {
            if let Stage::Fit { step, .. } = s {
                if step % 250 == 0 {
                    eprintln!("  step {step} at {:.1} s", t0.elapsed().as_secs_f64());
                }
            } else {
                eprintln!("  {s:?} at {:.1} s ({:.1} s)", t0.elapsed().as_secs_f64(), last.elapsed().as_secs_f64());
                last = std::time::Instant::now();
            }
        }, &AtomicBool::new(false))
        .unwrap()
        .unwrap();
        eprintln!("{model}: {:.1} s, light vs native on the training signal {:.2} dB", t0.elapsed().as_secs_f64(), made.null_db);
        write_f32s(&out.join("native.f32"), &native.render(&x));
        std::fs::write(out.join("light.oslt"), &made.blob).unwrap();
    }
}
