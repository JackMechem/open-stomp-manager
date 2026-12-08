//! Conversions for the Open Stomp custom firmware (private): a NAM model's A2-Lite submodel and a cab IR
//! (WAV) into the firmware's formats, wrapped in its slot image. Rust ports of soran-firmware-mod's
//! tools/nam2os.py and tools/ir2os.py; the byte layouts must stay identical to them.

use open_stomp::ir::{Wav, resample};
use serde_json::Value;

pub const KIND_NAM: u32 = 1;
pub const KIND_IR: u32 = 2;
/// Longest IR the firmware convolves (dsp/ir_conv.h IR_MAX): 85 ms at 48 kHz.
pub const IR_MAX: usize = 4096;
const FS: u32 = 48000;
/// 5 ms fade-out where a long IR is cut.
const FADE: usize = 240;

/// A converted file, ready to upload.
pub struct Converted {
    pub image: Vec<u8>,
    pub name: String,
    pub description: String,
    /// An IR's leading silence dropped, in samples at 48 kHz (0 for NAM models).
    pub skip: usize,
}

/// Slot image: "OSSB", u32 version 1, u32 kind, u32 payload length, u32 payload CRC-32, f32 loudness,
/// name[32], 16 reserved bytes (72 bytes), then the payload. Since v37 the name runs on into the reserved
/// bytes: up to 47 characters, NUL-terminated (nam2os.slot_image); older firmware shows the first 31.
pub fn slot_image(kind: u32, payload: &[u8], name: &str, loudness: f32) -> Vec<u8> {
    let mut v = b"OSSB".to_vec();
    for w in [1, kind, payload.len() as u32, crc32(payload)] {
        v.extend_from_slice(&w.to_le_bytes());
    }
    v.extend_from_slice(&loudness.to_le_bytes());
    v.extend_from_slice(header_name(name).as_bytes());
    v.resize(72, 0);
    v.extend_from_slice(payload);
    v
}

/// Longest slot name (the header's 48 bytes, NUL-terminated).
pub const SLOT_NAME_MAX: usize = 47;

/// A slot header's name as nam2os.py writes it: ASCII (others become '?'), 47 characters at most.
pub fn header_name(name: &str) -> String {
    name.chars().take(SLOT_NAME_MAX).map(|c| if c.is_ascii() { c } else { '?' }).collect()
}

/// CRC-32 (zlib / IEEE).
pub fn crc32(data: &[u8]) -> u32 {
    let mut c = !0u32;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 };
        }
    }
    !c
}

/// At most 31 bytes (cut on a character boundary), zero-padded to 32.
fn name_bytes(name: &str) -> [u8; 32] {
    let mut out = [0u8; 32];
    let mut n = 0;
    for ch in name.chars() {
        let mut b = [0; 4];
        let s = ch.encode_utf8(&mut b).as_bytes();
        if n + s.len() > 31 {
            break;
        }
        out[n..n + s.len()].copy_from_slice(s);
        n += s.len();
    }
    out
}

fn short(name: &str) -> String {
    let b = name_bytes(name);
    String::from_utf8_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(32)]).into_owned()
}

// ---- NAM ---------------------------------------------------------------------------------------

/// The A2-Lite submodel: the smallest WaveNet in a SlimmableContainer, or a plain WaveNet.
fn pick_lite(o: &Value) -> Result<&Value, String> {
    match o["architecture"].as_str() {
        Some("WaveNet") => Ok(o),
        Some("SlimmableContainer") => o["config"]["submodels"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|s| &s["model"])
            .filter(|m| m["architecture"] == "WaveNet")
            .min_by_key(|m| m["weights"].as_array().map_or(usize::MAX, |w| w.len()))
            .ok_or_else(|| "no WaveNet submodel".to_string()),
        other => Err(format!("unsupported architecture {other:?} (needs an A2 model)")),
    }
}

fn per_layer(v: &Value, n: usize) -> Vec<Value> {
    match v.as_array() {
        Some(a) => a.clone(),
        None => vec![v.clone(); n],
    }
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Object(o)) => !o.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
    }
}

/// `active` of an optional sub-object, with a default.
fn active(la: &Value, key: &str, default: bool) -> bool {
    match la.get(key) {
        Some(Value::Object(o)) => o.get("active").and_then(Value::as_bool).unwrap_or(default),
        _ => default,
    }
}

/// A .nam file's A2-Lite submodel as the firmware's OSNM blob, named `name` (or its metadata name, or
/// `fallback`). Everything the firmware engine can't run exactly is refused.
pub fn nam(o: &Value, name: Option<&str>, fallback: &str) -> Result<Converted, String> {
    let m = pick_lite(o)?;
    let c = &m["config"];
    let layers = c["layers"].as_array().ok_or("no layer arrays")?;
    if layers.len() != 1 {
        return Err(format!("{} layer arrays (A2-Lite has 1)", layers.len()));
    }
    if truthy(c.get("head")) || truthy(c.get("condition_dsp")) {
        return Err("post-stack head / condition DSP not supported".into());
    }
    let la = &layers[0];
    let ch = la["channels"].as_u64().ok_or("no channel count")? as usize;
    let checks = [
        (la["input_size"] == 1 && la["condition_size"] == 1, "input/condition size must be 1"),
        (la.get("bottleneck").and_then(Value::as_u64).is_none_or(|b| b as usize == ch), "bottleneck != channels"),
        (active(la, "layer1x1", true), "layer1x1 must be active"),
        (!active(la, "head1x1", false), "head1x1 not supported"),
        (la.get("groups_input").and_then(Value::as_u64).unwrap_or(1) == 1
            && la.get("groups_input_mixin").and_then(Value::as_u64).unwrap_or(1) == 1, "groups != 1"),
        (la.as_object().is_none_or(|o| o.keys().filter(|k| k.ends_with("_film")).all(|k| !active(la, k, false))),
            "FiLM not supported"),
    ];
    if let Some((_, why)) = checks.iter().find(|(ok, _)| !ok) {
        return Err((*why).into());
    }
    let dil: Vec<u32> = la["dilations"].as_array().ok_or("no dilations")?.iter().map(|d| d.as_u64().unwrap_or(0) as u32).collect();
    let l = dil.len();
    let ks: Vec<usize> = per_layer(la.get("kernel_sizes").unwrap_or(&la["kernel_size"]), l)
        .iter()
        .map(|k| k.as_u64().unwrap_or(0) as usize)
        .collect();
    let gate_default = Value::String(if truthy(la.get("gated")) { "gated" } else { "none" }.into());
    if per_layer(la.get("gating_mode").unwrap_or(&gate_default), l).iter().any(|g| g != "none") {
        return Err("gated layers not supported".into());
    }
    let mut slopes = Vec::with_capacity(l);
    for a in per_layer(&la["activation"], l) {
        let name = a.as_str().or_else(|| a["type"].as_str()).unwrap_or("");
        match name {
            "LeakyReLU" => slopes.push(if a.is_string() { 0.01 } else { a["negative_slope"].as_f64().unwrap_or(0.01) } as f32),
            "ReLU" => slopes.push(0.0),
            other => return Err(format!("activation {other:?} not supported")),
        }
    }
    if ks.len() != l || ks.iter().any(|&k| k == 0) {
        return Err("bad kernel sizes".into());
    }
    let head = match la.get("head") {
        Some(h) if truthy(Some(h)) => h.clone(),
        _ => serde_json::json!({"out_channels": la.get("head_size"), "kernel_size": 1, "bias": la.get("head_bias").cloned().unwrap_or(Value::Bool(false))}),
    };
    if head["out_channels"] != 1 {
        return Err("head must have 1 output".into());
    }
    let hk = head.get("kernel_size").and_then(Value::as_u64).unwrap_or(1) as usize;
    if head.get("head_dilation").and_then(Value::as_u64).unwrap_or(1) != 1 {
        return Err("head dilation not supported".into());
    }
    let hbias = head.get("bias").and_then(Value::as_bool).unwrap_or(false);

    let w: Vec<f32> = m["weights"].as_array().ok_or("no weights")?.iter().map(|v| v.as_f64().unwrap_or(0.0) as f32).collect();
    let mut pos = 0usize;
    let mut take = |n: usize| -> Result<Vec<f32>, String> {
        if pos + n > w.len() {
            return Err("weights too short for the config".into());
        }
        pos += n;
        Ok(w[pos - n..pos].to_vec())
    };
    // NAM order: for out, for in, for tap; then bias. Returned as [tap][out][in].
    let mut conv = |cout: usize, cin: usize, k: usize, bias: bool| -> Result<(Vec<f32>, Vec<f32>), String> {
        let src = take(cout * cin * k)?;
        let mut out = vec![0.0; k * cout * cin];
        let mut it = src.into_iter();
        for o in 0..cout {
            for i in 0..cin {
                for t in 0..k {
                    out[(t * cout + o) * cin + i] = it.next().unwrap_or(0.0);
                }
            }
        }
        let b = if bias { take(cout)? } else { vec![0.0; cout] };
        Ok((out, b))
    };
    let mut blob_w = conv(ch, 1, 1, false)?.0;
    for &k in &ks {
        let (cw, cb) = conv(ch, ch, k, true)?;
        let (mw, _) = conv(ch, 1, 1, false)?;
        let (lw, lb) = conv(ch, ch, 1, true)?;
        for part in [cw, cb, mw, lw, lb] {
            blob_w.extend(part);
        }
    }
    let (hw, hb) = conv(1, ch, hk, hbias)?;
    blob_w.extend(hw);
    blob_w.extend(hb);
    let head_scale = take(1)?[0];
    drop(take);
    if pos != w.len() {
        return Err(format!("weights: used {pos} of {}", w.len()));
    }

    let sr = m["sample_rate"].as_f64().or_else(|| o["sample_rate"].as_f64()).unwrap_or(48000.0) as f32;
    let meta_name = o["metadata"]["name"].as_str().filter(|s| !s.is_empty());
    let given = name.filter(|s| !s.is_empty());
    // the model blob keeps its own 31-byte name; the slot header takes a given name whole (47), as oslink.py
    let name = short(given.or(meta_name).unwrap_or(fallback));
    let slot_name = header_name(given.unwrap_or(&name));
    let mut blob = b"OSNM".to_vec();
    for v in [1u32, ch as u32, l as u32, hk as u32] {
        blob.extend_from_slice(&v.to_le_bytes());
    }
    blob.extend_from_slice(&head_scale.to_le_bytes());
    blob.extend_from_slice(&sr.to_le_bytes());
    blob.extend_from_slice(&name_bytes(&name));
    for i in 0..l {
        blob.extend_from_slice(&(ks[i] as u32).to_le_bytes());
        blob.extend_from_slice(&dil[i].to_le_bytes());
        blob.extend_from_slice(&slopes[i].to_le_bytes());
    }
    for v in &blob_w {
        blob.extend_from_slice(&v.to_le_bytes());
    }
    let loud = o["metadata"]["loudness"].as_f64().unwrap_or(-18.0) as f32;
    let heavy = if ch > 3 || blob_w.len() > 1871 { " (bigger than A2-Lite: may be too heavy)" } else { "" };
    Ok(Converted {
        image: slot_image(KIND_NAM, &blob, &slot_name, loud),
        description: format!("A2-Lite, {ch} channels, {l} layers, loudness {loud:.1} dB{heavy}"),
        name: slot_name,
        skip: 0,
    })
}

// ---- IR ----------------------------------------------------------------------------------------

/// Average power gain (dB) of `h` over log-spaced frequencies 60 Hz..6 kHz.
fn band_gain_db(h: &[f32]) -> f64 {
    const POINTS: usize = 96;
    let (lo, hi) = (60.0f64, 6000.0f64);
    let mut total = 0.0;
    for i in 0..POINTS {
        let f = lo * (hi / lo).powf(i as f64 / (POINTS - 1) as f64);
        let w = -2.0 * std::f64::consts::PI * f / FS as f64;
        let (mut re, mut im) = (0.0, 0.0);
        for (k, &v) in h.iter().enumerate() {
            let a = w * k as f64;
            re += v as f64 * a.cos();
            im += v as f64 * a.sin();
        }
        total += re * re + im * im;
    }
    10.0 * (total / POINTS as f64 + 1e-30).log10()
}

/// A cab IR (any WAV) as the firmware's OSIR blob: first channel, resampled to 48 kHz, cut to IR_MAX
/// samples with a short fade, level-matched (60 Hz..6 kHz average power gain = 0 dB).
pub fn ir(wav_bytes: &[u8], name: &str) -> Result<Converted, String> {
    let wav = Wav::parse(wav_bytes).map_err(|e| format!("can't read the WAV: {e:?}"))?;
    let x = wav.channels.first().filter(|c| !c.is_empty()).ok_or("empty WAV")?;
    let mut h = resample(x, wav.sample_rate, FS);
    // leading silence only delays the sound: start 2 samples before the first within 40 dB of the peak
    // (ir2os.py; the firmware does the same at load from v38)
    let peak = h.iter().fold(0f64, |m, &v| m.max((v as f64).abs()));
    let on = h.iter().position(|&v| (v as f64).abs() >= peak * 0.01).unwrap_or(0);
    let skip = on.saturating_sub(2);
    h.drain(..skip);
    let trimmed = h.len() > IR_MAX;
    if trimmed {
        h.truncate(IR_MAX);
        for i in 0..FADE {
            h[IR_MAX - FADE + i] *= 0.5 * (1.0 + (std::f32::consts::PI * (i + 1) as f32 / FADE as f32).cos());
        }
    }
    while h.len() > 1 && h.last() == Some(&0.0) {
        h.pop();
    }
    let g = band_gain_db(&h);
    if g < -120.0 {
        return Err("the IR is silent".into());
    }
    let k = 10f64.powf(-g / 20.0) as f32;
    let mut blob = b"OSIR".to_vec();
    blob.extend_from_slice(&1u32.to_le_bytes());
    blob.extend_from_slice(&(h.len() as u32).to_le_bytes());
    blob.extend_from_slice(&(FS as f32).to_le_bytes());
    for v in &h {
        blob.extend_from_slice(&(v * k).to_le_bytes());
    }
    let name = header_name(name);
    Ok(Converted {
        image: slot_image(KIND_IR, &blob, &name, -g as f32),
        description: format!(
            "{} ms at 48 kHz{}, level {:+.1} dB{}",
            h.len() * 1000 / FS as usize,
            if trimmed { " (cut to 85 ms)" } else { "" },
            -g,
            if skip > 0 { format!(", {:.1} ms of silence trimmed", skip as f64 / 48.0) } else { String::new() }
        ),
        name,
        skip,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc32_matches_zlib() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn names_are_cut_to_31_bytes() {
        assert_eq!(short("a".repeat(40).as_str()).len(), 31);
        assert_eq!(short("ééééééééééééééééé").len(), 30); // never half a character
    }

    /// 48 kHz mono 16-bit, `lead` zero samples then a decaying impulse.
    fn wav16(lead: usize) -> Vec<u8> {
        let s: Vec<i16> = (0..lead).map(|_| 0).chain((0..480).map(|i| (16000.0 * (-(i as f32) / 40.0).exp()) as i16)).collect();
        let data: Vec<u8> = s.iter().flat_map(|v| v.to_le_bytes()).collect();
        let mut w = b"RIFF".to_vec();
        w.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        for v in [16u32, 1 | (1 << 16), 48000, 96000, 2 | (16 << 16)] {
            w.extend_from_slice(&v.to_le_bytes());
        }
        w.extend_from_slice(b"data");
        w.extend_from_slice(&(data.len() as u32).to_le_bytes());
        w.extend_from_slice(&data);
        w
    }

    #[test]
    fn leading_silence_is_trimmed() {
        let plain = ir(&wav16(0), "x").unwrap();
        assert_eq!(plain.skip, 0);
        assert!(!plain.description.contains("trimmed"), "{}", plain.description);
        // 3 ms of zeros: all but the 2 before the onset go
        let late = ir(&wav16(144), "x").unwrap();
        assert_eq!(late.skip, 142);
        assert!(late.description.ends_with(", 3.0 ms of silence trimmed"), "{}", late.description);
        let two = ir(&wav16(2), "x").unwrap();
        assert_eq!(two.skip, 0);
        assert_eq!(late.image, two.image);
    }

    #[test]
    fn slot_names_take_47_characters() {
        let long = "Fender Twin Reverb 65 | Clean Bright SM57 Cap Edge";
        let img = slot_image(KIND_IR, b"abcd", long, -1.5);
        assert_eq!(img.len(), 72 + 4);
        assert_eq!(&img[24..71], &long.as_bytes()[..47]);
        assert_eq!(img[71], 0);
        assert_eq!(&img[72..], b"abcd");
        // a short name: NUL then zeros to the end of the header, as before v37
        let img = slot_image(KIND_NAM, b"", "Café", 0.0);
        assert_eq!(&img[24..29], b"Caf?\0");
        assert!(img[29..72].iter().all(|&b| b == 0));
    }
}

/// Byte-for-byte against soran-firmware-mod's Python tools: `FW_PARITY_DIR` holds m*.nam / ir*.wav with
/// the .ossb images nam2os.py / ir2os.py made of them. Skipped without it.
#[cfg(test)]
mod parity {
    use super::*;

    /// The name `<stem>.long.ossb` was made with (oslink.nam_image / ir_image with this name).
    const LONG: &str = "Ampeg SVT 610 Pack Long Name | MD421 Off Axis Bright Cap";

    #[test]
    fn matches_the_python_tools() {
        let Ok(dir) = std::env::var("FW_PARITY_DIR") else { return };
        let mut n = 0;
        for e in std::fs::read_dir(&dir).unwrap().flatten() {
            let p = e.path();
            let stem = p.file_stem().unwrap().to_string_lossy().into_owned();
            let ext = p.extension().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
            for (want_file, name) in [(p.with_extension("ossb"), None), (p.with_extension("long.ossb"), Some(LONG))] {
                let Ok(want) = std::fs::read(&want_file) else { continue };
                let tag = format!("{stem}{}", if name.is_some() { " (long name)" } else { "" });
                if ext == "nam" {
                    let o: Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
                    let got = nam(&o, name, &stem).unwrap().image;
                    assert!(got == want, "{tag}: NAM image differs from nam2os.py");
                    n += 1;
                } else if ext == "wav" {
                    // the resamplers differ, so only 48 kHz files compare; within float rounding
                    let got = ir(&std::fs::read(&p).unwrap(), name.unwrap_or(&stem)).unwrap().image;
                    assert_eq!(got.len(), want.len(), "{tag}: IR length");
                    assert_eq!(got[..16], want[..16], "{tag}: IR header"); // the CRC differs with rounding
                    assert_eq!(got[24..72], want[24..72], "{tag}: IR name");
                    let f = |b: &[u8], i: usize| f32::from_le_bytes(b[i..i + 4].try_into().unwrap());
                    let (mut maxd, mut peak) = (0f32, 0f32);
                    for i in (72 + 16..got.len()).step_by(4) {
                        maxd = maxd.max((f(&got, i) - f(&want, i)).abs());
                        peak = peak.max(f(&want, i).abs());
                    }
                    assert!(maxd < peak * 1e-4, "{tag}: IR samples differ by {maxd} (peak {peak})");
                    n += 1;
                }
            }
        }
        assert!(n > 0, "nothing compared in {dir}");
        eprintln!("parity: {n} images identical to the Python tools");
    }
}
