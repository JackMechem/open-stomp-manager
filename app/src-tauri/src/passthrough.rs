//! Passthrough (Settings > Audio): plays an input device, normally the pedal's USB audio, on an output device such as
//! the computer's speakers, live, until it is turned off. It only uses the computer's audio devices, so it works the
//! same with SORAN's firmware and the Open Stomp firmware, and never talks to the pedal.
//!
//! - **Devices** come from `cpal`'s default host: PulseAudio (or PipeWire's PulseAudio server) on Linux when it runs,
//!   so the pedal stays shared with a recording program, ALSA otherwise; CoreAudio on macOS, WASAPI on Windows.
//! - **Streams** are opened at each device's own rate and channel count (so the system's settings aren't changed),
//!   with small buffers (256 frames) where the device takes them. [`crate::passthrough_dsp`] resamples between the
//!   two, maps the channels and follows the clock drift.
//! - **A thread** owns the two streams (cpal's streams can't move between threads on every system), and watches them:
//!   a device that reports it is gone, that stops calling back for two seconds, or that is no longer listed (unplugged:
//!   PulseAudio would move the stream to another device), stops the passthrough with a message.
//! - The frontend gets the state as `passthrough` events ([`PassState`]): on start and stop, and once a second while
//!   it runs, with the latency.

use std::str::FromStr;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, DeviceId, ErrorKind, FromSample, SampleFormat, SizedSample, StreamConfig, SupportedBufferSize};
use serde::Serialize;

use crate::passthrough_dsp::{self, Reader, Shared, Writer, gain_of};

/// Frames per device buffer asked for: 5.3 ms at 48 kHz.
const BUFFER_FRAMES: u32 = 256;
/// A device that hasn't called back for this long is taken as gone (twice as long to get going).
const STALL: Duration = Duration::from_secs(2);
/// How long opening a stream may take.
const OPEN_TIMEOUT: Duration = Duration::from_secs(4);
/// How often the frontend hears the latency while running.
const REPORT: Duration = Duration::from_secs(1);
/// How often the devices are looked for: PulseAudio and PipeWire move a stream whose device went away to the default
/// one (a pedal unplugged would go on as the laptop's microphone, into its speakers), so that is stopped here.
const PRESENT: Duration = Duration::from_millis(500);

/// An audio device, as the device lists show it.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AudioDevice {
    /// cpal's id (`pulseaudio:alsa_input.usb-…`), kept in the app's settings.
    pub id: String,
    pub name: String,
    /// The system's default device.
    pub default: bool,
    /// Looks like the pedal (the name has "stomp" in it: "JME STOMPBOX", "Open Stomp custom firmware").
    pub pedal: bool,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Devices {
    /// The audio system: PulseAudio, ALSA, CoreAudio, WASAPI.
    pub host: String,
    /// The system's default first.
    pub inputs: Vec<AudioDevice>,
    pub outputs: Vec<AudioDevice>,
}

/// What the frontend shows (the `passthrough` event).
#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct PassState {
    pub running: bool,
    pub input: Option<String>,
    pub output: Option<String>,
    /// "48 kHz stereo → 44.1 kHz stereo".
    pub format: Option<String>,
    /// The whole delay, input to output, as far as the devices report it.
    pub latency_ms: Option<f64>,
    /// Times the output ran out of sound (each adds a little latency).
    pub underruns: u64,
    /// Why it stopped or couldn't start.
    pub error: Option<String>,
}

fn is_pedal(name: &str) -> bool {
    name.to_lowercase().contains("stomp")
}

fn name_of(d: &cpal::Device) -> String {
    d.description().map(|d| d.name().to_string()).or_else(|_| d.id().map(|i| i.id().to_string())).unwrap_or_else(|_| "Unknown device".into())
}

/// The input and output devices, the system's default first in each.
pub fn devices() -> Result<Devices, String> {
    let host = cpal::default_host();
    let default_in = host.default_input_device().and_then(|d| d.id().ok());
    let default_out = host.default_output_device().and_then(|d| d.id().ok());
    let list = |devices: Vec<cpal::Device>, default: &Option<DeviceId>| {
        let mut v: Vec<AudioDevice> = devices
            .iter()
            .filter_map(|d| {
                let id = d.id().ok()?;
                // PulseAudio's "Monitor of …" sources play back what goes to an output: no use here, and a loop
                if id.id().ends_with(".monitor") {
                    return None;
                }
                let name = name_of(d);
                Some(AudioDevice { default: default.as_ref() == Some(&id), pedal: is_pedal(&name), id: id.to_string(), name })
            })
            .collect();
        v.sort_by_key(|d| !d.default);
        v
    };
    let inputs = host.input_devices().map_err(|e| format!("Couldn't list the audio inputs: {e}"))?.collect();
    let outputs = host.output_devices().map_err(|e| format!("Couldn't list the audio outputs: {e}"))?.collect();
    Ok(Devices { host: host.id().name().to_string(), inputs: list(inputs, &default_in), outputs: list(outputs, &default_out) })
}

fn find(host: &cpal::Host, id: &str, what: &str) -> Result<cpal::Device, String> {
    let parsed = DeviceId::from_str(id).map_err(|e| format!("The {what} isn't a device of this computer ({e})."))?;
    host.device_by_id(&parsed).ok_or_else(|| format!("The {what} isn't connected."))
}

/// The device's own rate and channel count; f32 samples if it takes them; small buffers if it takes them.
fn config(default: cpal::SupportedStreamConfig, ranges: Vec<cpal::SupportedStreamConfigRange>) -> (StreamConfig, SampleFormat) {
    let rate = default.sample_rate();
    let channels = default.channels();
    let f32_ok = ranges.iter().any(|r| r.channels() == channels && r.sample_format() == SampleFormat::F32 && r.contains_rate(rate));
    let format = if f32_ok { SampleFormat::F32 } else { default.sample_format() };
    let buffer_size = match default.buffer_size() {
        SupportedBufferSize::Range { min, max } => BufferSize::Fixed(BUFFER_FRAMES.clamp(*min, *max)),
        SupportedBufferSize::Unknown => BufferSize::Default,
    };
    (StreamConfig { channels, sample_rate: rate, buffer_size }, format)
}

fn describe(c: &StreamConfig) -> String {
    let khz = c.sample_rate as f64 / 1000.0;
    let ch = match c.channels {
        1 => "mono".to_string(),
        2 => "stereo".to_string(),
        n => format!("{n} channels"),
    };
    format!("{} kHz {ch}", if khz.fract() == 0.0 { format!("{khz:.0}") } else { format!("{khz}") })
}

/// Errors from the streams that end the passthrough; the rest (xruns, a changed default device) are harmless.
fn fatal(kind: ErrorKind) -> bool {
    !matches!(kind, ErrorKind::Xrun | ErrorKind::DeviceChanged | ErrorKind::RealtimeDenied)
}

enum Msg {
    Stop,
    Failed(String),
}

fn on_error(tx: &Sender<Msg>, device: &str) -> impl FnMut(cpal::Error) + Send + 'static {
    let tx = tx.clone();
    let device = device.to_string();
    move |e: cpal::Error| {
        if !fatal(e.kind()) {
            return;
        }
        let text = match e.kind() {
            ErrorKind::DeviceNotAvailable | ErrorKind::StreamInvalidated | ErrorKind::HostUnavailable => format!("{device} went away ({e})."),
            _ => format!("{device}: {e}"),
        };
        let _ = tx.send(Msg::Failed(text));
    }
}

fn build_input<T>(dev: &cpal::Device, cfg: &StreamConfig, mut w: Writer, shared: Arc<Shared>, err: impl FnMut(cpal::Error) + Send + 'static) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = cfg.channels as usize;
    dev.build_input_stream::<T, _, _>(
        *cfg,
        move |data: &[T], info: &cpal::InputCallbackInfo| {
            let ts = info.timestamp();
            if let Some(d) = ts.callback.checked_duration_since(ts.capture).filter(|d| *d < Duration::from_millis(500)) {
                shared.in_latency_us.store(d.as_micros() as u64, Ordering::Relaxed);
            }
            w.push(data, channels, |s| s.to_sample::<f32>());
        },
        err,
        Some(OPEN_TIMEOUT),
    )
}

fn build_output<T>(dev: &cpal::Device, cfg: &StreamConfig, mut r: Reader, shared: Arc<Shared>, err: impl FnMut(cpal::Error) + Send + 'static) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample + FromSample<f32>,
{
    let channels = cfg.channels as usize;
    r.set_out_rate(cfg.sample_rate);
    let mut buf: Vec<f32> = Vec::with_capacity(8192);
    dev.build_output_stream::<T, _, _>(
        *cfg,
        move |data: &mut [T], info: &cpal::OutputCallbackInfo| {
            let ts = info.timestamp();
            if let Some(d) = ts.playback.checked_duration_since(ts.callback).filter(|d| *d < Duration::from_millis(500)) {
                shared.out_latency_us.store(d.as_micros() as u64, Ordering::Relaxed);
            }
            buf.resize(data.len(), 0.0);
            r.render(&mut buf, channels);
            for (d, s) in data.iter_mut().zip(&buf) {
                *d = T::from_sample(*s);
            }
        },
        err,
        Some(OPEN_TIMEOUT),
    )
}

/// `$f::<T>(args)` with T the sample type of `$format`, its error as text.
macro_rules! by_format {
    ($format:expr, $f:ident ( $($arg:expr),* )) => {
        match $format {
            SampleFormat::F32 => $f::<f32>($($arg),*).map_err(|e| e.to_string()),
            SampleFormat::I16 => $f::<i16>($($arg),*).map_err(|e| e.to_string()),
            SampleFormat::I32 => $f::<i32>($($arg),*).map_err(|e| e.to_string()),
            SampleFormat::I24 => $f::<cpal::I24>($($arg),*).map_err(|e| e.to_string()),
            SampleFormat::U16 => $f::<u16>($($arg),*).map_err(|e| e.to_string()),
            SampleFormat::U8 => $f::<u8>($($arg),*).map_err(|e| e.to_string()),
            SampleFormat::I8 => $f::<i8>($($arg),*).map_err(|e| e.to_string()),
            SampleFormat::F64 => $f::<f64>($($arg),*).map_err(|e| e.to_string()),
            other => Err(format!("its samples ({other}) aren't supported")),
        }
    };
}

/// Open and start both streams; returns them and the state to show.
fn open(host: &cpal::Host, input: &str, output: &str, shared: &Arc<Shared>, tx: &Sender<Msg>) -> Result<(cpal::Stream, cpal::Stream, PassState), String> {
    let in_dev = find(host, input, "input")?;
    let out_dev = find(host, output, "output")?;
    let (in_name, out_name) = (name_of(&in_dev), name_of(&out_dev));
    let in_default = in_dev.default_input_config().map_err(|e| format!("Couldn't open {in_name}: {e}"))?;
    let in_ranges = in_dev.supported_input_configs().map(|r| r.collect()).unwrap_or_default();
    let (mut in_cfg, in_format) = config(in_default, in_ranges);
    let out_default = out_dev.default_output_config().map_err(|e| format!("Couldn't open {out_name}: {e}"))?;
    let out_ranges = out_dev.supported_output_configs().map(|r| r.collect()).unwrap_or_default();
    let (mut out_cfg, out_format) = config(out_default, out_ranges);

    // both streams on one ring; the output built first, so it is there when the input's first buffers come
    let build = |in_cfg: &StreamConfig, out_cfg: &StreamConfig| -> Result<(cpal::Stream, cpal::Stream), String> {
        let (writer, reader) = passthrough_dsp::ring(in_cfg.sample_rate, shared.clone());
        let out = by_format!(out_format, build_output(&out_dev, out_cfg, reader, shared.clone(), on_error(tx, &out_name)))
            .map_err(|e| format!("Couldn't open {out_name}: {e}"))?;
        let inp = by_format!(in_format, build_input(&in_dev, in_cfg, writer, shared.clone(), on_error(tx, &in_name)))
            .map_err(|e| format!("Couldn't open {in_name}: {e}"))?;
        Ok((inp, out))
    };
    let (inp, out) = match build(&in_cfg, &out_cfg) {
        Ok(s) => s,
        // a device that refuses the small buffers: its own size
        Err(_) if in_cfg.buffer_size != BufferSize::Default || out_cfg.buffer_size != BufferSize::Default => {
            in_cfg.buffer_size = BufferSize::Default;
            out_cfg.buffer_size = BufferSize::Default;
            build(&in_cfg, &out_cfg)?
        }
        Err(e) => return Err(e),
    };
    out.play().map_err(|e| format!("Couldn't start {out_name}: {e}"))?;
    inp.play().map_err(|e| format!("Couldn't start {in_name}: {e}"))?;
    let state = PassState {
        running: true,
        input: Some(in_name),
        output: Some(out_name),
        format: Some(format!("{} → {}", describe(&in_cfg), describe(&out_cfg))),
        ..PassState::default()
    };
    Ok((inp, out, state))
}

/// Wait for a stop, a stream's error, a device that stopped calling back or one that `gone` (called every
/// [`PRESENT`]) says is no longer there; returns the error, if any. Calls `report` once a second with the latency,
/// averaged over that second (the devices' own figures jump about).
fn watch(
    rx: &mpsc::Receiver<Msg>,
    shared: &Shared,
    state: &PassState,
    stall: Duration,
    mut gone: impl FnMut() -> Option<String>,
    mut report: impl FnMut(f64),
) -> Option<String> {
    let start = Instant::now();
    let mut sides = [(0u64, start), (0u64, start)];
    let (mut reported, mut looked) = (start, start);
    let (mut latency, mut samples) = (0.0, 0);
    loop {
        match rx.recv_timeout((stall / 8).min(Duration::from_millis(250))) {
            Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected) => return None,
            Ok(Msg::Failed(e)) => return Some(e),
            Err(RecvTimeoutError::Timeout) => {}
        }
        let now = Instant::now();
        let calls = [shared.in_calls.load(Ordering::Relaxed), shared.out_calls.load(Ordering::Relaxed)];
        for (i, (seen, at)) in sides.iter_mut().enumerate() {
            if calls[i] != *seen {
                *seen = calls[i];
                *at = now;
            } else if now - *at > if *seen == 0 { 2 * stall } else { stall } {
                let name = if i == 0 { &state.input } else { &state.output };
                let name = name.as_deref().unwrap_or("The device");
                return Some(if i == 0 {
                    format!("{name} stopped sending audio. Was it unplugged?")
                } else {
                    format!("{name} stopped playing. Was it unplugged?")
                });
            }
        }
        if now - looked >= PRESENT {
            looked = now;
            if let Some(e) = gone() {
                return Some(e);
            }
        }
        latency += shared.latency_ms();
        samples += 1;
        if now - reported >= REPORT {
            reported = now;
            report(latency / samples as f64);
            (latency, samples) = (0.0, 0);
        }
    }
}

/// The passthrough's state and its thread; `notify` hears every change of state.
pub struct Engine {
    shared: Arc<EngineShared>,
    running: Mutex<Option<Running>>,
    /// The playing passthrough's levels, apart from `running`, which is held while devices open (seconds, at worst):
    /// the volume never waits for that.
    levels: Mutex<Option<Arc<Shared>>>,
}

struct EngineShared {
    state: Mutex<PassState>,
    notify: Box<dyn Fn(&PassState) + Send + Sync>,
}

impl EngineShared {
    fn publish(&self, s: PassState) {
        (self.notify)(&s);
        *self.state.lock().unwrap() = s;
    }
}

struct Running {
    tx: Sender<Msg>,
    thread: JoinHandle<()>,
}

impl Engine {
    pub fn new(notify: impl Fn(&PassState) + Send + Sync + 'static) -> Engine {
        let shared = Arc::new(EngineShared { state: Mutex::new(PassState::default()), notify: Box::new(notify) });
        Engine { shared, running: Mutex::new(None), levels: Mutex::new(None) }
    }

    pub fn state(&self) -> PassState {
        self.shared.state.lock().unwrap().clone()
    }

    /// Play `input` on `output` (ids from [`devices`]) at `volume` (0–100); stops what was playing first. Returns once
    /// both streams run, or with why they don't.
    pub fn start(&self, input: String, output: String, volume: f64) -> Result<PassState, String> {
        let mut running = self.running.lock().unwrap();
        if let Some(r) = running.take() {
            let _ = r.tx.send(Msg::Stop);
            let _ = r.thread.join();
        }
        let shared = Shared::new(gain_of(volume));
        *self.levels.lock().unwrap() = Some(shared.clone());
        let (tx, rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        let thread = {
            let (shared, tx, engine) = (shared.clone(), tx.clone(), self.shared.clone());
            thread::Builder::new()
                .name("passthrough".into())
                .spawn(move || {
                    let host = cpal::default_host();
                    let (inp, out, state) = match open(&host, &input, &output, &shared, &tx) {
                        Ok(s) => s,
                        Err(e) => {
                            let _ = ready_tx.send(Err(e));
                            return;
                        }
                    };
                    engine.publish(state.clone());
                    let _ = ready_tx.send(Ok(state.clone()));
                    let gone = || {
                        let missing = |id: &str| DeviceId::from_str(id).ok().and_then(|id| host.device_by_id(&id)).is_none();
                        let name = |n: &Option<String>| n.clone().unwrap_or_default();
                        if missing(&input) {
                            Some(format!("{} was disconnected.", name(&state.input)))
                        } else if missing(&output) {
                            Some(format!("{} was disconnected.", name(&state.output)))
                        } else {
                            None
                        }
                    };
                    let error = watch(&rx, &shared, &state, STALL, gone, |latency| {
                        let mut s = state.clone();
                        s.latency_ms = Some(latency);
                        s.underruns = shared.underruns.load(Ordering::Relaxed);
                        engine.publish(s);
                    });
                    drop(inp);
                    drop(out);
                    engine.publish(PassState { error, ..PassState::default() });
                })
                .map_err(|e| e.to_string())?
        };
        match ready_rx.recv() {
            Ok(Ok(state)) => {
                *running = Some(Running { tx, thread });
                Ok(state)
            }
            Ok(Err(e)) => {
                let _ = thread.join();
                self.shared.publish(PassState { error: Some(e.clone()), ..PassState::default() });
                Err(e)
            }
            Err(_) => {
                let _ = thread.join();
                let e = "The audio thread stopped.".to_string();
                self.shared.publish(PassState { error: Some(e.clone()), ..PassState::default() });
                Err(e)
            }
        }
    }

    /// Stop playing (nothing happens when it isn't).
    pub fn stop(&self) {
        if let Some(r) = self.running.lock().unwrap().take() {
            let _ = r.tx.send(Msg::Stop);
            let _ = r.thread.join();
        }
    }

    /// The volume, 0–100, while playing (or opening).
    pub fn set_volume(&self, volume: f64) {
        if let Some(s) = self.levels.lock().unwrap().as_ref() {
            s.set_gain(gain_of(volume));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pedal_names() {
        assert!(is_pedal("JME STOMPBOX Analog Stereo"));
        assert!(is_pedal("Open Stomp custom firmware Analog Stereo"));
        assert!(!is_pedal("Built-in Audio Analog Stereo"));
    }

    #[test]
    fn formats() {
        let c = |rate, channels| StreamConfig { channels, sample_rate: rate, buffer_size: BufferSize::Default };
        assert_eq!(describe(&c(48_000, 2)), "48 kHz stereo");
        assert_eq!(describe(&c(44_100, 1)), "44.1 kHz mono");
        assert_eq!(describe(&c(96_000, 4)), "96 kHz 4 channels");
    }

    #[test]
    fn harmless_errors_dont_stop_it() {
        assert!(!fatal(ErrorKind::Xrun));
        assert!(!fatal(ErrorKind::DeviceChanged));
        assert!(fatal(ErrorKind::DeviceNotAvailable));
        assert!(fatal(ErrorKind::StreamInvalidated));
    }

    #[test]
    fn watch_stops_on_errors_stops_and_stalls() {
        let state = PassState { input: Some("JME STOMPBOX".into()), output: Some("Speakers".into()), ..PassState::default() };
        let stall = Duration::from_millis(80);
        // a stream's error
        let shared = Shared::new(1.0);
        let (tx, rx) = mpsc::channel();
        let mut errors = on_error(&tx, "JME STOMPBOX");
        errors(cpal::Error::with_message(ErrorKind::Xrun, "late"));
        errors(cpal::Error::with_message(ErrorKind::DeviceNotAvailable, "gone"));
        let e = watch(&rx, &shared, &state, stall, || None, |_| {}).unwrap();
        assert!(e.starts_with("JME STOMPBOX went away"), "{e}");
        // turned off
        tx.send(Msg::Stop).unwrap();
        assert_eq!(watch(&rx, &shared, &state, stall, || None, |_| {}), None);
        // a device no longer listed
        let e = watch(&rx, &shared, &state, Duration::from_secs(5), || Some("JME STOMPBOX was disconnected.".into()), |_| {});
        assert_eq!(e.as_deref(), Some("JME STOMPBOX was disconnected."));
        // the input stops calling back (unplugged) while the output carries on
        let feeder = {
            let shared = shared.clone();
            thread::spawn(move || {
                for i in 0..40 {
                    if i < 5 {
                        shared.in_calls.fetch_add(1, Ordering::Relaxed);
                    }
                    shared.out_calls.fetch_add(1, Ordering::Relaxed);
                    thread::sleep(Duration::from_millis(10));
                }
            })
        };
        let e = watch(&rx, &shared, &state, stall, || None, |_| {}).unwrap();
        assert_eq!(e, "JME STOMPBOX stopped sending audio. Was it unplugged?");
        feeder.join().unwrap();
    }

    /// The audio devices of this computer: `cargo test -p open-stomp-manager list_audio_devices -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn list_audio_devices() {
        let d = devices().unwrap();
        println!("host: {}", d.host);
        for (what, list) in [("in", &d.inputs), ("out", &d.outputs)] {
            for a in list {
                println!("{what:>3} {}{} {:?}  [{}]", if a.default { "*" } else { " " }, if a.pedal { "P" } else { " " }, a.name, a.id);
            }
        }
    }

    /// Run a passthrough for real for `PASS_SECONDS` (default 10) seconds, from `PASS_IN` (default: the pedal, else
    /// the default input) to `PASS_OUT` (default: the default output), at `PASS_VOLUME` (default 0: silent, but
    /// everything runs). Prints the state each second.
    #[test]
    #[ignore]
    fn run_passthrough() {
        let d = devices().unwrap();
        let input = std::env::var("PASS_IN").ok().or_else(|| d.inputs.iter().find(|a| a.pedal).or(d.inputs.first()).map(|a| a.id.clone())).expect("no input");
        let output = std::env::var("PASS_OUT").ok().or_else(|| d.outputs.first().map(|a| a.id.clone())).expect("no output");
        let volume = std::env::var("PASS_VOLUME").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0);
        let seconds = std::env::var("PASS_SECONDS").ok().and_then(|v| v.parse().ok()).unwrap_or(10);
        let engine = Engine::new(|s| println!("{s:?}"));
        let state = engine.start(input, output, volume).unwrap();
        assert!(state.running);
        thread::sleep(Duration::from_secs(seconds));
        let last = engine.state();
        engine.stop();
        assert!(last.running, "stopped by itself: {:?}", last.error);
        assert!(!engine.state().running);
    }
}
