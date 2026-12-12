//! Passthrough's signal path, without any audio device: the input callback's [`Writer`] pushes stereo frames into a
//! lock-free ring, the output callback's [`Reader`] takes them out at the output's rate. Both run on the audio
//! threads, so neither locks or allocates (the Reader's scratch buffer grows only when a device hands it a bigger
//! buffer than before).
//!
//! - **Resampling:** cubic Hermite (Catmull-Rom) interpolation between the input frames, 4 taps a sample. Much
//!   cleaner than linear interpolation (which dulls the top end and varies it as the position drifts) and still cheap.
//!   It has no anti-aliasing filter, so going down from 48 to 44.1 kHz folds anything above 22 kHz back; a guitar
//!   signal after a cab has next to nothing there. In the tests below everything but the tone stays at about −92 dB
//!   for 1 kHz at 48 → 44.1 kHz and at the same rate; 44.1 → 48 kHz gives −74 dB at 1 kHz and −59 dB at 3 kHz.
//! - **Clock drift:** the two devices' clocks never run at quite the same speed, so the ring would slowly fill or
//!   empty. The Reader keeps it at a target fill by nudging the resampling ratio (a slow PI control, at most ±0.2 %,
//!   3.5 cents; real drift is around 0.01 %), so it corrects without a click. Only a big jump (a device that stalled)
//!   drops frames.
//! - **Target fill:** one input buffer plus one output buffer plus 1.5 ms, from the buffer sizes the devices actually
//!   use. After an underrun (the output found the ring empty) it waits for the target again with 2 ms more, up to
//!   [`MAX_EXTRA`]: a system that can't keep up gets a bit more latency instead of crackling.
//! - **Clicks:** the sound fades in over 5 ms when it starts or comes back after an underrun, fades out (an
//!   exponential, 0.5 ms) from the last sample on an underrun, and the volume glides (20 ms) instead of jumping.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};

/// A stereo frame: the pedal sends stereo; a mono input is copied to both sides.
pub type Frame = [f32; 2];

/// The ring holds this much input (in seconds); the Writer drops frames once it is full.
pub const RING_SECONDS: f64 = 1.0;
/// The buffer sizes the target allows for are the largest of the last 2 to 4 seconds, so a big first buffer (some
/// systems start with one) doesn't keep the latency up.
const PEAK_WINDOW: f64 = 2.0;
/// Most the resampling ratio is nudged to follow the fill.
const MAX_CORRECTION: f64 = 0.002;
/// The drift control is a PI controller on the fill error (in seconds): 1 ms off the target nudges the ratio by
/// 0.02 % (0.35 cents) at once...
const KP: f64 = 0.2;
/// ...and the integral learns the clocks' actual difference, so the fill settles on the target whatever the drift.
/// Critically damped with KP (KP² / 4): it settles in about 10 s, slowly enough that the pitch never moves noticeably.
const KI: f64 = KP * KP / 4.0;
/// How fast the measured fill follows the ring (seconds); long enough to average out the buffers' arrival.
const FILL_SMOOTHING: f64 = 1.0;
/// Headroom above one input and one output buffer.
const MARGIN: f64 = 0.0015;
/// Added to the target after each underrun...
const EXTRA_STEP: f64 = 0.002;
/// ...up to this.
pub const MAX_EXTRA: f64 = 0.040;
/// More than this above the target (seconds, besides the target itself) is dropped at once.
const EXCESS: f64 = 0.030;
const FADE_IN: f64 = 0.005;
/// The fade-out's time constant: down 60 dB in about 3.5 ms.
const FADE_OUT: f64 = 0.0005;
const GAIN_GLIDE: f64 = 0.020;

/// The volume slider (0–100) as a gain: a cubic taper, so the slider's travel feels even (50 is about −18 dB).
pub fn gain_of(volume: f64) -> f32 {
    let v = (volume / 100.0).clamp(0.0, 1.0);
    (v * v * v) as f32
}

/// What both sides share with each other and with the thread that watches them (all atomics).
#[derive(Default)]
pub struct Shared {
    /// The volume, as `f32` bits ([`gain_of`]).
    gain: AtomicU32,
    /// Largest input buffer lately (frames, [`Peak`]).
    pub in_chunk: AtomicUsize,
    /// Largest output buffer lately (frames).
    pub out_chunk: AtomicUsize,
    /// Callbacks so far, to tell a device that stopped.
    pub in_calls: AtomicU64,
    pub out_calls: AtomicU64,
    /// Times the output found the ring empty.
    pub underruns: AtomicU64,
    /// Frames dropped: the ring was full, or far above the target.
    pub dropped: AtomicU64,
    /// The smoothed fill (µs of input).
    pub fill_us: AtomicU64,
    /// The devices' own latency, from their timestamps (µs; 0 when not reported).
    pub in_latency_us: AtomicU64,
    pub out_latency_us: AtomicU64,
}

impl Shared {
    pub fn new(gain: f32) -> Arc<Shared> {
        let s = Shared::default();
        s.set_gain(gain);
        Arc::new(s)
    }

    pub fn set_gain(&self, gain: f32) {
        self.gain.store(gain.to_bits(), Ordering::Relaxed);
    }

    fn gain(&self) -> f32 {
        f32::from_bits(self.gain.load(Ordering::Relaxed))
    }

    /// The whole delay from the input's converter to the output's, in milliseconds: the devices' own latency and
    /// the time a frame waits in the ring.
    pub fn latency_ms(&self) -> f64 {
        let us = self.in_latency_us.load(Ordering::Relaxed) + self.fill_us.load(Ordering::Relaxed) + self.out_latency_us.load(Ordering::Relaxed);
        us as f64 / 1000.0
    }
}

/// A ring for `in_rate` input: [`RING_SECONDS`] long.
pub fn ring(in_rate: u32, shared: Arc<Shared>) -> (Writer, Reader) {
    let cap = (in_rate as f64 * RING_SECONDS) as usize;
    let (tx, rx) = rtrb::RingBuffer::new(cap.max(64));
    let chunk = Peak::new((in_rate as f64 * PEAK_WINDOW) as usize);
    (Writer { tx, shared: shared.clone(), chunk }, Reader::new(rx, shared, in_rate))
}

/// The input side.
pub struct Writer {
    tx: rtrb::Producer<Frame>,
    shared: Arc<Shared>,
    chunk: Peak,
}

impl Writer {
    /// Push an interleaved buffer of `channels` channels: mono goes to both sides, more than two keep the first two.
    pub fn push<T: Copy>(&mut self, data: &[T], channels: usize, to_f32: impl Fn(T) -> f32) {
        let channels = channels.max(1);
        let frames = data.len() / channels;
        self.shared.in_calls.fetch_add(1, Ordering::Relaxed);
        self.shared.in_chunk.store(self.chunk.add(frames), Ordering::Relaxed);
        let mut dropped = 0;
        for f in data.chunks_exact(channels) {
            let l = to_f32(f[0]);
            let r = if channels > 1 { to_f32(f[1]) } else { l };
            if self.tx.push([l, r]).is_err() {
                dropped += 1;
            }
        }
        if dropped > 0 {
            self.shared.dropped.fetch_add(dropped, Ordering::Relaxed);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    /// Waiting for the ring to reach the target (start, and after an underrun).
    Filling,
    Playing,
}

/// The output side: resampling, the drift control, volume and fades.
pub struct Reader {
    rx: rtrb::Consumer<Frame>,
    shared: Arc<Shared>,
    in_rate: f64,
    /// The rates' ratio (input frames per output frame), set by [`Reader::set_out_rate`].
    nominal: f64,
    out_rate: f64,
    mode: Mode,
    /// The last four input frames: x[-1], x[0], x[1], x[2]; output is between x[0] and x[1].
    hist: [Frame; 4],
    /// Position between x[0] and x[1], 0..1.
    frac: f64,
    /// Smoothed fill (input frames).
    fill: f64,
    /// The drift control's integral: the clocks' difference as it has learnt it.
    drift: f64,
    /// Extra target after underruns (seconds).
    extra: f64,
    /// Largest output buffer lately (output frames).
    out_chunk: Peak,
    gain: f32,
    /// Fade in (0..1) after Filling.
    fade: f32,
    /// What was last played, to fade out from on an underrun.
    last: Frame,
    scratch: Vec<Frame>,
}

impl Reader {
    fn new(rx: rtrb::Consumer<Frame>, shared: Arc<Shared>, in_rate: u32) -> Reader {
        let gain = shared.gain();
        Reader {
            rx,
            shared,
            in_rate: in_rate as f64,
            nominal: 1.0,
            out_rate: in_rate as f64,
            mode: Mode::Filling,
            hist: [[0.0; 2]; 4],
            frac: 0.0,
            fill: 0.0,
            drift: 0.0,
            extra: 0.0,
            out_chunk: Peak::new((in_rate as f64 * PEAK_WINDOW) as usize),
            gain,
            fade: 0.0,
            last: [0.0; 2],
            scratch: Vec::with_capacity(8192),
        }
    }

    pub fn set_out_rate(&mut self, out_rate: u32) {
        self.out_rate = out_rate as f64;
        self.nominal = self.in_rate / self.out_rate;
        self.out_chunk = Peak::new((self.out_rate * PEAK_WINDOW) as usize);
    }

    /// The fill to keep (input frames).
    fn target(&self) -> f64 {
        let in_chunk = self.shared.in_chunk.load(Ordering::Relaxed) as f64;
        let out_chunk = self.out_chunk.get() as f64 * self.nominal;
        in_chunk + out_chunk + (MARGIN + self.extra) * self.in_rate
    }

    /// Fill an interleaved output buffer of `channels` channels.
    pub fn render(&mut self, out: &mut [f32], channels: usize) {
        let channels = channels.max(1);
        let frames = out.len() / channels;
        if self.scratch.len() < frames {
            self.scratch.resize(frames, [0.0; 2]);
        }
        let mut scratch = std::mem::take(&mut self.scratch);
        self.render_frames(&mut scratch[..frames]);
        interleave(&scratch[..frames], out, channels);
        self.scratch = scratch;
    }

    fn render_frames(&mut self, out: &mut [Frame]) {
        self.shared.out_calls.fetch_add(1, Ordering::Relaxed);
        if out.is_empty() {
            return;
        }
        let peak = self.out_chunk.add(out.len());
        self.shared.out_chunk.store(peak, Ordering::Relaxed);
        let available = self.rx.slots() as f64;
        let target = self.target();
        let step = match self.mode {
            Mode::Filling => {
                if available < target {
                    self.silence(out, 0);
                    return;
                }
                // start right at the target: anything over it would only be latency to work off slowly
                let over = (available - target) as usize;
                for _ in 0..over {
                    let _ = self.rx.pop();
                }
                self.mode = Mode::Playing;
                self.fill = target;
                self.fade = 0.0;
                self.nominal
            }
            Mode::Playing => {
                let a = 1.0 - (-(out.len() as f64) / (self.out_rate * FILL_SMOOTHING)).exp();
                self.fill += a * (available - self.fill);
                // far too much (a device stalled, then caught up): drop down to the target at once
                if available > target + EXCESS * self.in_rate {
                    let drop = (available - target) as usize;
                    for _ in 0..drop {
                        let _ = self.rx.pop();
                    }
                    self.shared.dropped.fetch_add(drop as u64, Ordering::Relaxed);
                    self.fill = target;
                }
                let error = (self.fill - target) / self.in_rate;
                let dt = out.len() as f64 / self.out_rate;
                self.drift = (self.drift + KI * error * dt).clamp(-MAX_CORRECTION, MAX_CORRECTION);
                self.nominal * (1.0 + (KP * error + self.drift).clamp(-MAX_CORRECTION, MAX_CORRECTION))
            }
        };
        self.shared.fill_us.store((self.fill / self.in_rate * 1e6) as u64, Ordering::Relaxed);

        let glide = 1.0 - (-1.0 / (self.out_rate * GAIN_GLIDE)).exp() as f32;
        let fade_step = (1.0 / (self.out_rate * FADE_IN)) as f32;
        let goal = self.shared.gain();
        for i in 0..out.len() {
            while self.frac >= 1.0 {
                match self.rx.pop() {
                    Ok(f) => {
                        self.hist = [self.hist[1], self.hist[2], self.hist[3], f];
                        self.frac -= 1.0;
                    }
                    Err(_) => {
                        // the ring ran dry: fade out, wait for the (now larger) target again
                        self.shared.underruns.fetch_add(1, Ordering::Relaxed);
                        self.extra = (self.extra + EXTRA_STEP).min(MAX_EXTRA);
                        self.mode = Mode::Filling;
                        self.silence(out, i);
                        return;
                    }
                }
            }
            let [xm, x0, x1, x2] = self.hist;
            let t = self.frac as f32;
            let s = |c: usize| hermite(xm[c], x0[c], x1[c], x2[c], t);
            self.gain += (goal - self.gain) * glide;
            self.fade = (self.fade + fade_step).min(1.0);
            let g = self.gain * self.fade;
            out[i] = [s(0) * g, s(1) * g];
            self.frac += step;
        }
        self.last = out[out.len().saturating_sub(1)];
    }

    /// Fill `out[from..]` with the last sample played dying away (an exponential, so it carries on smoothly into the
    /// next buffer when this one ends first), then silence.
    fn silence(&mut self, out: &mut [Frame], from: usize) {
        let mut v = if from > 0 { out[from - 1] } else { self.last };
        let k = (-1.0 / (self.out_rate * FADE_OUT)).exp() as f32;
        for o in &mut out[from..] {
            v = v.map(|x| if x.abs() < 1e-6 { 0.0 } else { x * k });
            *o = v;
        }
        self.last = v;
    }
}

/// The largest buffer size of the current window and the one before it (windows of `window` frames).
struct Peak {
    window: usize,
    left: usize,
    current: usize,
    previous: usize,
}

impl Peak {
    fn new(window: usize) -> Peak {
        Peak { window, left: window, current: 0, previous: 0 }
    }

    fn get(&self) -> usize {
        self.current.max(self.previous)
    }

    /// A buffer of `n` frames; the peak.
    fn add(&mut self, n: usize) -> usize {
        self.current = self.current.max(n);
        if n >= self.left {
            self.previous = self.current;
            self.current = 0;
            self.left = self.window;
        } else {
            self.left -= n;
        }
        self.get()
    }
}

/// Stereo frames into an interleaved buffer of `channels` channels: mono gets the average, channels after the
/// second are left silent.
fn interleave(frames: &[Frame], out: &mut [f32], channels: usize) {
    for (o, f) in out.chunks_exact_mut(channels).zip(frames) {
        if channels == 1 {
            o[0] = 0.5 * (f[0] + f[1]);
        } else {
            o[0] = f[0];
            o[1] = f[1];
            o[2..].fill(0.0);
        }
    }
}

/// Catmull-Rom spline through x0 and x1 (t = 0..1), shaped by their neighbours.
fn hermite(xm: f32, x0: f32, x1: f32, x2: f32, t: f32) -> f32 {
    let c1 = 0.5 * (x1 - xm);
    let c2 = xm - 2.5 * x0 + 2.0 * x1 - 0.5 * x2;
    let c3 = 0.5 * (x2 - xm) + 1.5 * (x0 - x1);
    ((c3 * t + c2) * t + c1) * t + x0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    /// A sine at `freq` from `start` (in seconds), `n` frames at `rate`.
    fn sine(freq: f64, rate: f64, start: usize, n: usize) -> Vec<f32> {
        (start..start + n).map(|i| (TAU * freq * i as f64 / rate).sin() as f32 * 0.5).collect()
    }

    /// The tone in the last 32768 samples of `x`: its frequency (Hz) and everything else (distortion, aliases and
    /// noise) relative to it (dB). A Blackman-Harris window keeps the tone's own leakage below -90 dB; slow pitch
    /// changes from the drift control stay inside the bins counted as the tone.
    fn analyse(x: &[f32], rate: f64) -> (f64, f64) {
        use rustfft::{FftPlanner, num_complex::Complex};
        let n = 32768;
        let x = &x[x.len() - n..];
        let w = |i: usize| {
            let t = TAU * i as f64 / n as f64;
            0.35875 - 0.48829 * t.cos() + 0.14128 * (2.0 * t).cos() - 0.01168 * (3.0 * t).cos()
        };
        let mut buf: Vec<Complex<f64>> = x.iter().enumerate().map(|(i, &v)| Complex::new(v as f64 * w(i), 0.0)).collect();
        FftPlanner::new().plan_fft_forward(n).process(&mut buf);
        let p: Vec<f64> = buf[..n / 2].iter().map(|c| c.norm_sqr()).collect();
        let peak = (5..n / 2).max_by(|&a, &b| p[a].total_cmp(&p[b])).unwrap();
        let lobe = peak - 8..=peak + 8;
        let tone: f64 = p[lobe.clone()].iter().sum();
        let centroid: f64 = lobe.clone().map(|k| k as f64 * p[k]).sum::<f64>() / tone;
        let rest: f64 = p[5..].iter().sum::<f64>() - tone;
        (centroid * rate / n as f64, 10.0 * (rest / tone).log10())
    }

    #[test]
    fn hermite_goes_through_the_points_and_follows_a_line() {
        assert_eq!(hermite(1.0, 2.0, 3.0, 4.0, 0.0), 2.0);
        assert!((hermite(1.0, 2.0, 3.0, 4.0, 1.0) - 3.0).abs() < 1e-6);
        assert!((hermite(1.0, 2.0, 3.0, 4.0, 0.25) - 2.25).abs() < 1e-6);
    }

    #[test]
    fn volume_taper() {
        assert_eq!(gain_of(0.0), 0.0);
        assert_eq!(gain_of(100.0), 1.0);
        assert_eq!(gain_of(150.0), 1.0);
        let db = 20.0 * (gain_of(50.0) as f64).log10();
        assert!((db + 18.06).abs() < 0.1, "{db}");
    }

    #[test]
    fn writer_maps_channels() {
        let shared = Shared::new(1.0);
        let (mut w, mut r) = ring(48_000, shared.clone());
        w.push(&[0.25f32, -0.5], 1, |s| s);
        w.push(&[0.1f32, 0.2, 0.3, 0.4, 0.5, 0.6], 3, |s| s);
        w.push(&[16384i16, -16384], 2, |s| s as f32 / 32768.0);
        let got: Vec<Frame> = std::iter::from_fn(|| r.rx.pop().ok()).collect();
        assert_eq!(got, vec![[0.25, 0.25], [-0.5, -0.5], [0.1, 0.2], [0.4, 0.5], [0.5, -0.5]]);
        assert_eq!(shared.in_chunk.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn a_full_ring_drops_and_counts() {
        let shared = Shared::new(1.0);
        let (mut w, _r) = ring(100, shared.clone()); // 100 frames
        w.push(&vec![0.0f32; 150], 1, |s| s);
        assert_eq!(shared.dropped.load(Ordering::Relaxed), 50);
    }

    #[test]
    fn buffer_peak_forgets_old_buffers() {
        let mut p = Peak::new(1000);
        assert_eq!(p.add(900), 900);
        for _ in 0..9 {
            assert_eq!(p.add(100), 900);
        }
        // a whole window without it
        for _ in 0..10 {
            p.add(100);
        }
        assert_eq!(p.get(), 100);
    }

    #[test]
    fn output_channels() {
        let frames = [[0.5, -0.25], [1.0, 0.0]];
        let mut mono = [9.0f32; 2];
        interleave(&frames, &mut mono, 1);
        assert_eq!(mono, [0.125, 0.5]);
        let mut quad = [9.0f32; 8];
        interleave(&frames, &mut quad, 4);
        assert_eq!(quad, [0.5, -0.25, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0]);
    }

    /// Push `n` frames of `value` in buffers of 256, like an input device.
    fn feed(w: &mut Writer, value: f32, n: usize) {
        for _ in 0..n / 256 {
            w.push(&[value; 256], 1, |s| s);
        }
    }

    /// Drive a Writer and a Reader like two devices: `in_block` frames at `in_rate`, `out_block` at `out_rate`, the
    /// input clock running `skew` faster than nominal. Returns the output (left channel) and the Reader.
    fn simulate(in_rate: f64, out_rate: f64, in_block: usize, out_block: usize, skew: f64, seconds: f64, freq: f64) -> (Vec<f32>, Arc<Shared>) {
        let shared = Shared::new(1.0);
        let (mut w, mut r) = ring(in_rate as u32, shared.clone());
        r.set_out_rate(out_rate as u32);
        let true_in_rate = in_rate * (1.0 + skew);
        let (mut t_in, mut t_out) = (0.0, 0.0);
        let (mut sent, mut out) = (0usize, Vec::new());
        let mut buf = vec![0.0f32; out_block * 2];
        while t_out < seconds {
            // whichever device's next buffer is due first
            if t_in <= t_out {
                let x = sine(freq, in_rate, sent, in_block);
                w.push(&x, 1, |s| s);
                sent += in_block;
                t_in += in_block as f64 / true_in_rate;
            } else {
                r.render(&mut buf, 2);
                out.extend(buf.iter().step_by(2));
                t_out += out_block as f64 / out_rate;
            }
        }
        (out, shared)
    }

    #[test]
    fn same_rate_is_clean_and_keeps_its_fill() {
        let (out, shared) = simulate(48_000.0, 48_000.0, 256, 256, 0.0, 4.0, 1000.0);
        assert_eq!(shared.underruns.load(Ordering::Relaxed), 0);
        assert_eq!(shared.dropped.load(Ordering::Relaxed), 0);
        let (freq, rest) = analyse(&out, 48_000.0);
        println!("same rate: {freq:.2} Hz, rest {rest:.1} dB");
        assert!((freq - 1000.0).abs() < 0.5, "{freq} Hz");
        assert!(rest < -80.0, "{rest} dB");
        // one input + one output buffer + 1.5 ms: about 12 ms
        let fill_ms = shared.fill_us.load(Ordering::Relaxed) as f64 / 1000.0;
        assert!((8.0..16.0).contains(&fill_ms), "{fill_ms} ms");
    }

    #[test]
    fn resamples_48k_to_44k1() {
        let (out, shared) = simulate(48_000.0, 44_100.0, 480, 441, 0.0, 4.0, 1000.0);
        assert_eq!(shared.underruns.load(Ordering::Relaxed), 0);
        // the tone keeps its pitch at the output's rate
        let (freq, rest) = analyse(&out, 44_100.0);
        println!("48 to 44.1 kHz: {freq:.2} Hz, rest {rest:.1} dB");
        assert!((freq - 1000.0).abs() < 0.5, "{freq} Hz");
        assert!(rest < -70.0, "{rest} dB");
    }

    #[test]
    fn resamples_44k1_to_48k() {
        for (tone, limit) in [(1000.0, -70.0), (3000.0, -50.0)] {
            let (out, shared) = simulate(44_100.0, 48_000.0, 441, 512, 0.0, 15.0, tone);
            assert_eq!(shared.underruns.load(Ordering::Relaxed), 0);
            let (freq, rest) = analyse(&out, 48_000.0);
            println!("44.1 to 48 kHz: {freq:.2} Hz, rest {rest:.1} dB");
            assert!((freq - tone).abs() < 0.5, "{freq} Hz");
            assert!(rest < limit, "{rest} dB");
        }
    }

    #[test]
    fn follows_clock_drift_without_dropping() {
        // the input clock 0.02 % fast, then 0.02 % slow (more than real clocks drift): the ring neither overflows nor
        // runs dry, and the fill settles back on the target
        for skew in [2e-4, -2e-4] {
            let (out, shared) = simulate(48_000.0, 48_000.0, 128, 512, skew, 60.0, 440.0);
            assert_eq!(shared.underruns.load(Ordering::Relaxed), 0, "skew {skew}");
            assert_eq!(shared.dropped.load(Ordering::Relaxed), 0, "skew {skew}");
            // one input + one output buffer + 1.5 ms: 15 ms
            let fill_ms = shared.fill_us.load(Ordering::Relaxed) as f64 / 1000.0;
            assert!((fill_ms - 14.8).abs() < 1.0, "skew {skew}: {fill_ms} ms");
            // still a clean tone, at the slightly shifted pitch the input clock gives it
            let (freq, rest) = analyse(&out, 48_000.0);
            println!("skew {skew}: {freq:.3} Hz, rest {rest:.1} dB, fill {fill_ms:.1} ms");
            assert!((freq - 440.0 * (1.0 + skew)).abs() < 0.1, "skew {skew}: {freq} Hz");
            assert!(rest < -80.0, "skew {skew}: {rest} dB");
        }
    }

    #[test]
    fn an_underrun_fades_out_and_raises_the_target() {
        let shared = Shared::new(1.0);
        let (mut w, mut r) = ring(48_000, shared.clone());
        r.set_out_rate(48_000);
        let mut buf = vec![0.0f32; 512];
        // fill past the target, play, then starve it
        feed(&mut w, 0.5, 2048);
        r.render(&mut buf, 2);
        assert!(buf.iter().any(|&s| s != 0.0));
        let before = r.target();
        for _ in 0..20 {
            r.render(&mut buf, 2);
            if shared.underruns.load(Ordering::Relaxed) > 0 {
                break;
            }
        }
        assert_eq!(shared.underruns.load(Ordering::Relaxed), 1);
        assert_eq!(r.mode, Mode::Filling);
        assert!(r.target() > before);
        // no jump: the fade carries on into the next buffer and dies away, then silence until the ring is back at
        // the target
        let mut joined = buf.clone();
        r.render(&mut buf, 2);
        joined.extend(&buf);
        let max_step = joined.windows(3).map(|w| (w[2] - w[0]).abs()).fold(0.0, f32::max);
        assert!(max_step < 0.05, "{max_step}");
        for _ in 0..3 {
            r.render(&mut buf, 2);
        }
        assert!(buf.iter().all(|&s| s == 0.0));
    }

    #[test]
    fn a_stalled_output_drops_the_backlog() {
        let shared = Shared::new(1.0);
        let (mut w, mut r) = ring(48_000, shared.clone());
        r.set_out_rate(48_000);
        let mut buf = vec![0.0f32; 512];
        feed(&mut w, 0.1, 2048);
        r.render(&mut buf, 2);
        // the output stops for half a second while the input keeps coming
        feed(&mut w, 0.1, 24_064);
        r.render(&mut buf, 2);
        assert!(shared.dropped.load(Ordering::Relaxed) > 20_000);
        assert!((r.rx.slots() as f64) < r.target() + 512.0);
    }

    #[test]
    fn volume_glides() {
        let shared = Shared::new(0.0);
        let (mut w, mut r) = ring(48_000, shared.clone());
        r.set_out_rate(48_000);
        let mut buf = vec![0.0f32; 512];
        feed(&mut w, 0.5, 8192);
        r.render(&mut buf, 2);
        assert!(buf.iter().all(|&s| s == 0.0));
        shared.set_gain(1.0);
        r.render(&mut buf, 2);
        // rising, but not there after 256 frames (20 ms glide)
        assert!(buf[1] < buf[511] && buf[511] < 0.5 * 0.5);
        let steps = buf.iter().step_by(2).copied().collect::<Vec<_>>();
        assert!(steps.windows(2).all(|w| w[1] >= w[0]));
    }
}
