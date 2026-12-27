//! TONE3000 (https://www.tone3000.com/api): pick a tone on TONE3000 and bring its models into the import.
//!
//! The Select flow (OAuth 2.0 with PKCE, `prompt=select_tone`): the user's browser opens TONE3000's own catalog, the user
//! signs in there and picks a tone, and TONE3000 sends the browser back to [`redirect`], a one-shot listener on this
//! computer, with a code and the tone's id. The code becomes an access token (no client secret: the publishable key
//! is public by design), the tone and its models are read, and the models the user picks are downloaded into a folder
//! of their own under the system's temp folder, named after the tone, for the usual pack import (preview, slots,
//! names). Nothing is kept: no tokens are stored (each pick signs in through the browser, which TONE3000 remembers),
//! and the downloads are deleted before the next.

#[cfg(not(target_os = "wasi"))]
use std::io::{BufRead, BufReader, Write};
#[cfg(not(target_os = "wasi"))]
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64URL;
use open_stomp_flash::sha256::sha256;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::fw::Kind;

const BASE: &str = "https://www.tone3000.com";
/// The Manager's publishable key (TONE3000 settings): public, safe in an app anyone can read.
const CLIENT_ID: &str = "t3k_pub__DTw6C1VOOWIS3ulPrDHeZNvBI2Lrjvq";
#[cfg(not(target_os = "wasi"))]
const PORT: u16 = 47813;
#[cfg(not(target_os = "wasi"))]
fn redirect() -> String {
    "http://127.0.0.1:47813/callback".into()
}
/// The browser build (web/): a page beside the Manager's, which hands the answer over (web/public/tone3000.html).
/// TONE3000 has to know its address (its settings for the key above).
#[cfg(target_os = "wasi")]
fn redirect() -> String {
    webhost::ask_json("t3k_redirect", &Value::Null).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default()
}
/// How long the browser has to come back with a tone.
const WAIT: Duration = Duration::from_secs(10 * 60);
/// The largest model file taken (an A2 .nam is well under 1 MB, an IR a few MB).
const MAX_FILE: usize = 32 << 20;

/// Set to give up waiting for the browser.
static CANCEL: AtomicBool = AtomicBool::new(false);
/// The access token of the last pick, for downloading its models.
static TOKEN: Mutex<Option<String>> = Mutex::new(None);

/// A tone picked on TONE3000, as the frontend shows it (with its creator and licence, which must stay with it).
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Picked {
    pub id: String,
    pub title: String,
    pub creator: String,
    pub license: String,
    pub url: String,
    pub image: Option<String>,
    pub gear: String,
    pub models: Vec<Model>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    pub id: String,
    pub name: String,
    pub size: String,
    pub url: String,
}

/// `len` random bytes from the system's generator.
fn random(len: usize) -> Result<Vec<u8>, String> {
    let mut b = vec![0u8; len];
    getrandom::fill(&mut b).map_err(|e| format!("no random numbers: {e}"))?;
    Ok(b)
}

/// Percent-encoding for a query string or form body (RFC 3986 unreserved characters kept).
fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn dec(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => {
                match u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("zz"), 16) {
                    Ok(v) => {
                        out.push(v);
                        i += 3;
                        continue;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            b'+' => out.push(b' '),
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn query(pairs: &[(&str, &str)]) -> String {
    pairs.iter().map(|(k, v)| format!("{k}={}", enc(v))).collect::<Vec<_>>().join("&")
}

/// The authorize URL for the Select flow, NAM models (A2, what the pedal plays) or IRs.
fn authorize_url(kind: Kind, challenge: &str, state: &str) -> String {
    let redirect = redirect();
    let mut q = vec![
        ("client_id", CLIENT_ID),
        ("redirect_uri", redirect.as_str()),
        ("response_type", "code"),
        ("code_challenge", challenge),
        ("code_challenge_method", "S256"),
        ("state", state),
        ("prompt", "select_tone"),
    ];
    match kind {
        Kind::Nam => q.extend([("format", "nam"), ("architecture", "2")]),
        Kind::Ir => q.push(("format", "ir")),
    }
    format!("{BASE}/api/v1/oauth/authorize?{}", query(&q))
}

/// What came back to the redirect: Ok((code, tone id)), or why not.
fn callback(params: &[(String, String)], state: &str) -> Result<(String, String), String> {
    let get = |k: &str| params.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
    if get("canceled").as_deref() == Some("true") {
        return Err("No tone picked: TONE3000 was closed.".into());
    }
    if let Some(e) = get("error") {
        return Err(if e == "access_denied" { "TONE3000 sign-in was cancelled.".into() } else { format!("TONE3000 answered: {e}") });
    }
    if get("state").as_deref() != Some(state) {
        return Err("TONE3000's answer didn't match this request: try again.".into());
    }
    match (get("code"), get("tone_id")) {
        (Some(c), Some(t)) if !c.is_empty() && !t.is_empty() => Ok((c, t)),
        (Some(_), _) => Err("No tone picked on TONE3000.".into()),
        _ => Err("TONE3000 sent no sign-in code: try again.".into()),
    }
}

#[cfg(not(target_os = "wasi"))]
const PAGE: &str = "<!doctype html><meta charset=utf-8><title>Open Stomp Manager</title><body style=\"font:16px system-ui;margin:3em;max-width:32em\"><h1 style=\"font-size:20px\">Back to Open Stomp Manager</h1><p>{}</p><p style=\"color:#777\">You can close this tab.</p>";

/// A query string's names and values.
fn params(q: &str) -> Vec<(String, String)> {
    q.split('&').filter(|p| !p.is_empty()).map(|p| p.split_once('=').unwrap_or((p, ""))).map(|(k, v)| (dec(k), dec(v))).collect()
}

/// Answer one browser request on the listener: Some(the callback's query) for /callback, None for anything else.
#[cfg(not(target_os = "wasi"))]
fn serve(mut s: TcpStream) -> Option<Vec<(String, String)>> {
    s.set_read_timeout(Some(Duration::from_secs(5))).ok();
    let mut line = String::new();
    BufReader::new(&s).read_line(&mut line).ok()?;
    let path = line.split_whitespace().nth(1).unwrap_or("");
    let (route, q) = path.split_once('?').unwrap_or((path, ""));
    if route != "/callback" {
        let _ = s.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return None;
    }
    let params = params(q);
    let picked = params.iter().any(|(k, _)| k == "tone_id");
    let body = PAGE.replace("{}", if picked { "The tone is on its way to the Manager." } else { "No tone was picked." });
    let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
    Some(params)
}

/// Wait for the browser to come back to [`redirect`] (until [`WAIT`], or [`cancel`]).
#[cfg(not(target_os = "wasi"))]
fn wait_for_callback(l: &TcpListener) -> Result<Vec<(String, String)>, String> {
    l.set_nonblocking(true).map_err(|e| e.to_string())?;
    let start = Instant::now();
    loop {
        if CANCEL.load(Ordering::SeqCst) {
            return Err("Stopped waiting for TONE3000.".into());
        }
        if start.elapsed() > WAIT {
            return Err("No tone came back from TONE3000 within 10 minutes.".into());
        }
        match l.accept() {
            Ok((s, _)) => {
                s.set_nonblocking(false).ok();
                if let Some(p) = serve(s) {
                    return Ok(p);
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(100)),
            Err(e) => return Err(e.to_string()),
        }
    }
}

/// Give up waiting for the browser.
pub fn cancel() {
    CANCEL.store(true, Ordering::SeqCst);
}

async fn read_json(r: reqwest::Response, what: &str) -> Result<Value, String> {
    let status = r.status();
    let b = r.bytes().await.map_err(|e| format!("{what}: the answer broke off ({e})"))?;
    let v: Value = serde_json::from_slice(&b).unwrap_or(Value::Null);
    if !status.is_success() {
        let why = v["error_description"].as_str().or(v["error"].as_str()).or(v["message"].as_str()).map(str::to_string).unwrap_or_else(|| status.to_string());
        return Err(format!("{what}: TONE3000 answered {why}"));
    }
    Ok(v)
}

async fn token(c: &reqwest::Client, code: &str, verifier: &str) -> Result<String, String> {
    let body = query(&[("grant_type", "authorization_code"), ("code", code), ("code_verifier", verifier), ("redirect_uri", &redirect()), ("client_id", CLIENT_ID)]);
    let r = c
        .post(format!("{BASE}/api/v1/oauth/token"))
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .await
        .map_err(|e| format!("couldn't reach TONE3000 ({e})"))?;
    let v = read_json(r, "Signing in").await?;
    v["access_token"].as_str().map(str::to_string).ok_or_else(|| "TONE3000 sent no access token.".into())
}

async fn get_json(c: &reqwest::Client, token: &str, path: &str) -> Result<Value, String> {
    let r = c
        .get(format!("{BASE}/api/v1/{path}"))
        .bearer_auth(token)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| format!("couldn't reach TONE3000 ({e})"))?;
    read_json(r, "Reading the tone").await
}

fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

/// The tone and its models (A2 NAM models, or IRs), from the API's answers.
fn picked(tone: &Value, models: &Value) -> Picked {
    let user = &tone["user"];
    let creator = user["display_name"].as_str().filter(|s| !s.is_empty()).or(user["username"].as_str()).unwrap_or("").to_string();
    let models = models["data"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|m| m["model_url"].is_string())
                .map(|m| Model { id: text(&m["id"]), name: text(&m["name"]), size: text(&m["size"]), url: text(&m["model_url"]) })
                .collect()
        })
        .unwrap_or_default();
    Picked {
        id: text(&tone["id"]),
        title: text(&tone["title"]),
        creator,
        license: text(&tone["license"]),
        url: tone["url"].as_str().map(str::to_string).unwrap_or_else(|| format!("{BASE}/tones/{}", text(&tone["id"]))),
        image: tone["images"].as_array().and_then(|a| a.first()).and_then(|i| i.as_str()).map(str::to_string),
        gear: text(&tone["gear"]),
        models,
    }
}

/// Open TONE3000 and wait for what comes back to [`redirect`].
#[cfg(not(target_os = "wasi"))]
async fn answer(url: String) -> Result<Vec<(String, String)>, String> {
    let listener = TcpListener::bind(("127.0.0.1", PORT)).map_err(|e| format!("Couldn't listen for TONE3000's answer on port {PORT} ({e}): is another Manager open?"))?;
    tauri_plugin_opener::open_url(url, None::<&str>).map_err(|e| format!("Couldn't open the browser: {e}"))?;
    tauri::async_runtime::spawn_blocking(move || wait_for_callback(&listener)).await.map_err(|e| e.to_string())?
}

/// The browser build: the page opens the tab and keeps the answer until it is asked for.
#[cfg(target_os = "wasi")]
async fn answer(url: String) -> Result<Vec<(String, String)>, String> {
    webhost::ask("t3k_open", &Value::String(url), &[])?;
    let start = Instant::now();
    loop {
        if CANCEL.load(Ordering::SeqCst) {
            return Err("Stopped waiting for TONE3000.".into());
        }
        if start.elapsed() > WAIT {
            return Err("No tone came back from TONE3000 within 10 minutes.".into());
        }
        let q = webhost::ask("t3k_answer", &Value::Null, &[])?;
        if !q.is_empty() {
            return Ok(params(String::from_utf8_lossy(&q).trim_start_matches('?')));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Pick a tone on TONE3000: opens the browser, waits for it to come back, and reads the tone and its models.
pub async fn pick(kind: Kind) -> Result<Picked, String> {
    CANCEL.store(false, Ordering::SeqCst);
    let verifier = B64URL.encode(random(48)?);
    let challenge = B64URL.encode(sha256(verifier.as_bytes()));
    let state = B64URL.encode(random(16)?);
    let params = answer(authorize_url(kind, &challenge, &state)).await?;
    let (code, tone_id) = callback(&params, &state)?;
    let c = crate::fw_release::client()?;
    let token = token(&c, &code, &verifier).await?;
    let id = enc(&tone_id);
    let tone = get_json(&c, &token, &format!("tones/{id}")).await?;
    let arch = if kind == Kind::Nam { "&architecture=2" } else { "" };
    let models = get_json(&c, &token, &format!("models?tone_id={id}&page_size=300{arch}")).await?;
    *TOKEN.lock().unwrap() = Some(token);
    Ok(picked(&tone, &models))
}

/// A file name from a model's name (what the pack import names it by), with the kind's extension.
fn file_name(name: &str, kind: Kind, n: usize) -> String {
    let clean: String = name.chars().map(|c| if c.is_alphanumeric() || " -_().,&'+".contains(c) { c } else { ' ' }).collect();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let stem = if clean.is_empty() { format!("Model {}", n + 1) } else { clean };
    format!("{stem}.{}", if kind == Kind::Nam { "nam" } else { "wav" })
}

/// The folder downloads go to (emptied first: nothing from TONE3000 is kept between picks).
fn download_dir() -> PathBuf {
    crate::temp_root().join("open-stomp-tone3000")
}

/// Download the picked models into a folder named after the tone, for the pack import. Returns the folder.
pub async fn download(kind: Kind, title: &str, models: &[Model]) -> Result<String, String> {
    let token = TOKEN.lock().unwrap().clone().ok_or("Pick the tone on TONE3000 again: the sign-in has gone.")?;
    let root = download_dir();
    let _ = std::fs::remove_dir_all(&root);
    let folder = root.join(file_name(title, kind, 0).trim_end_matches(".nam").trim_end_matches(".wav"));
    std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let c = crate::fw_release::client()?;
    let mut used = std::collections::HashSet::new();
    for (i, m) in models.iter().enumerate() {
        // the access token goes only to TONE3000 itself; a link elsewhere (a file host) is fetched without it
        let ours = m.url.starts_with(&format!("{BASE}/")) || m.url.starts_with("https://tone3000.com/");
        if !ours && !m.url.starts_with("https://") {
            return Err(format!("{}: not a download link", m.name));
        }
        let req = c.get(&m.url);
        let req = if ours { req.bearer_auth(&token) } else { req };
        let r = req.send().await.map_err(|e| format!("{}: couldn't download it ({e})", m.name))?;
        if !r.status().is_success() {
            return Err(format!("{}: TONE3000 answered {}", m.name, r.status()));
        }
        let b = r.bytes().await.map_err(|e| format!("{}: the download broke off ({e})", m.name))?;
        if b.len() > MAX_FILE {
            return Err(format!("{}: far too big for a model", m.name));
        }
        let mut name = file_name(&m.name, kind, i);
        while !used.insert(name.to_lowercase()) {
            name = format!("{} {}", name.rsplit_once('.').map_or(name.as_str(), |x| x.0), i + 1) + if kind == Kind::Nam { ".nam" } else { ".wav" };
        }
        std::fs::write(folder.join(&name), &b).map_err(|e| format!("{name}: {e}"))?;
    }
    Ok(folder.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_authorize_url_asks_for_a2_models_or_irs() {
        let u = authorize_url(Kind::Nam, "abc-_", "st8");
        assert!(u.starts_with("https://www.tone3000.com/api/v1/oauth/authorize?client_id=t3k_pub__"));
        assert!(u.contains("&redirect_uri=http%3A%2F%2F127.0.0.1%3A47813%2Fcallback&response_type=code&code_challenge=abc-_"));
        assert!(u.contains("&code_challenge_method=S256&state=st8&prompt=select_tone&format=nam&architecture=2"));
        let u = authorize_url(Kind::Ir, "c", "s");
        assert!(u.ends_with("&format=ir"));
    }

    #[test]
    fn the_callback_needs_the_state_a_code_and_a_tone() {
        let p = |q: &[(&str, &str)]| q.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>();
        assert_eq!(callback(&p(&[("code", "c1"), ("state", "s"), ("tone_id", "42")]), "s"), Ok(("c1".into(), "42".into())));
        assert!(callback(&p(&[("code", "c1"), ("state", "x"), ("tone_id", "42")]), "s").unwrap_err().contains("didn't match"));
        assert!(callback(&p(&[("error", "access_denied"), ("state", "s")]), "s").unwrap_err().contains("cancelled"));
        assert!(callback(&p(&[("canceled", "true"), ("code", "c"), ("state", "s")]), "s").unwrap_err().contains("closed"));
        assert!(callback(&p(&[("code", "c1"), ("state", "s")]), "s").unwrap_err().contains("No tone"));
    }

    #[test]
    fn encoding_round_trips() {
        assert_eq!(enc("a b/é"), "a%20b%2F%C3%A9");
        assert_eq!(dec("a%20b%2F%C3%A9+c"), "a b/é c");
        assert_eq!(dec("100%"), "100%");
    }

    #[test]
    fn a_tone_and_its_models_from_the_api() {
        let tone = serde_json::json!({"id": 7, "title": "Plexi 1968", "license": "cc-by", "gear": "amp", "url": "https://www.tone3000.com/tones/plexi-7",
            "images": ["https://img/x.png"], "user": {"username": "amp_guy", "display_name": null}});
        let models = serde_json::json!({"data": [{"id": 1, "name": "Crunch", "size": "standard", "model_url": "https://www.tone3000.com/m/1"},
            {"id": 2, "name": "Lead", "size": "lite", "model_url": null}], "page": 1, "total": 2});
        let p = picked(&tone, &models);
        assert_eq!((p.id.as_str(), p.title.as_str(), p.creator.as_str(), p.license.as_str()), ("7", "Plexi 1968", "amp_guy", "cc-by"));
        assert_eq!(p.models.len(), 1, "a model without a download link is left out");
        assert_eq!((p.models[0].name.as_str(), p.models[0].url.as_str()), ("Crunch", "https://www.tone3000.com/m/1"));
    }

    #[test]
    fn file_names_are_tidy_and_have_the_kind() {
        assert_eq!(file_name("Crunch / Edge #2", Kind::Nam, 0), "Crunch Edge 2.nam");
        assert_eq!(file_name("", Kind::Ir, 2), "Model 3.wav");
    }
}
