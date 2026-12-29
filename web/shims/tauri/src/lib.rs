//! The part of Tauri the Manager uses, for the browser build: managed state, events to the page, folders, and commands
//! from the page (stream 0, see web/host).

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::ops::Deref;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde::Serialize;
use webhost::{Frame, Stream, tell};

pub use tauri_macros::{command, generate_handler};

#[derive(Debug)]
pub struct Error(String);
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Error {}
type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Default)]
pub struct AppHandle {
    managed: Arc<Mutex<HashMap<TypeId, &'static (dyn Any + Send + Sync)>>>,
}
pub type App = AppHandle;

impl AppHandle {
    pub fn handle(&self) -> &AppHandle {
        self
    }
    /// The page loads again (nothing else can be restarted here).
    pub fn restart(&self) -> ! {
        tell("reload", &serde_json::Value::Null, &[]);
        loop {
            std::thread::sleep(std::time::Duration::from_secs(60));
        }
    }
}

pub struct State<'a, T>(&'a T);
impl<T> Deref for State<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        self.0
    }
}

pub struct WebviewWindow;
impl WebviewWindow {
    pub fn set_title(&self, title: &str) -> Result<()> {
        tell("title", &serde_json::json!(title), &[]);
        Ok(())
    }
    pub fn open_devtools(&self) {}
}

pub trait Manager {
    fn app(&self) -> &AppHandle;
    /// (a managed value lives as long as the page)
    fn manage<T: Send + Sync + 'static>(&self, value: T) -> bool {
        self.app().managed.lock().unwrap().insert(TypeId::of::<T>(), Box::leak(Box::new(value))).is_none()
    }
    fn try_state<T: Send + Sync + 'static>(&self) -> Option<State<'_, T>> {
        let v = *self.app().managed.lock().unwrap().get(&TypeId::of::<T>())?;
        (v as &dyn Any).downcast_ref().map(State)
    }
    fn state<T: Send + Sync + 'static>(&self) -> State<'_, T> {
        self.try_state().expect("a managed state")
    }
    fn path(&self) -> Folders {
        Folders
    }
    fn get_webview_window(&self, _: &str) -> Option<WebviewWindow> {
        Some(WebviewWindow)
    }
}
impl Manager for AppHandle {
    fn app(&self) -> &AppHandle {
        self
    }
}

/// The page's own folders (web/host/fs.ts keeps them in the browser's storage).
pub struct Folders;
macro_rules! folders {
    ($($f:ident $p:literal)*) => { impl Folders { $(pub fn $f(&self) -> Result<PathBuf> { Ok(PathBuf::from($p)) })* } };
}
folders! {
    document_dir "/Documents" download_dir "/Downloads" picture_dir "/Pictures" home_dir "/"
    app_data_dir "/app/data" app_cache_dir "/app/cache" app_config_dir "/app/config" resource_dir "/app/resources"
}

pub trait Emitter {
    fn emit<S: Serialize>(&self, event: &str, payload: S) -> Result<()>;
}
impl Emitter for AppHandle {
    fn emit<S: Serialize>(&self, event: &str, payload: S) -> Result<()> {
        let b = serde_json::to_vec(&payload).map_err(|e| Error(e.to_string()))?;
        tell("event", &serde_json::json!(event), &b);
        Ok(())
    }
}

pub mod ipc {
    use serde::{Serialize, de::DeserializeOwned};

    pub type Args = serde_json::Value;
    pub type Run = fn(&crate::AppHandle, &Args) -> Result<Response, String>;
    /// What runs it, and whether it may take long (it then gets a thread).
    pub type Command = (Run, bool);

    /// A command's answer: JSON, or raw bytes.
    pub struct Response {
        pub(crate) raw: bool,
        pub(crate) bytes: Vec<u8>,
    }
    impl Response {
        pub fn new(bytes: impl Into<Vec<u8>>) -> Response {
            Response { raw: true, bytes: bytes.into() }
        }
    }

    pub fn json<T: Serialize>(v: &T) -> Result<Response, String> {
        serde_json::to_vec(v).map(|bytes| Response { raw: false, bytes }).map_err(|e| e.to_string())
    }
    pub fn arg<T: DeserializeOwned>(args: &Args, key: &str) -> Result<T, String> {
        T::deserialize(args.get(key).unwrap_or(&Args::Null)).map_err(|e| format!("{key}: {e}"))
    }
}

pub mod async_runtime {
    use std::future::Future;
    use std::pin::Pin;
    use std::task::{Context, Poll};

    pub struct JoinHandle<T>(tokio::sync::oneshot::Receiver<T>);
    impl<T> Future for JoinHandle<T> {
        type Output = crate::Result<T>;
        fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
            Pin::new(&mut self.0).poll(cx).map_err(|_| crate::Error("the task stopped".into()))
        }
    }

    pub fn block_on<F: Future>(f: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread().enable_time().build().expect("a runtime").block_on(f)
    }
    pub fn spawn_blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> JoinHandle<T> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        std::thread::spawn(move || {
            let _ = tx.send(f());
        });
        JoinHandle(rx)
    }
    pub fn spawn<F>(f: F) -> JoinHandle<F::Output>
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static,
    {
        spawn_blocking(move || block_on(f))
    }
}

pub enum RunEvent {
    Exit,
}
pub struct Context;
#[macro_export]
macro_rules! generate_context {
    () => {
        $crate::Context
    };
}

pub struct Plugin;
type Setup = Box<dyn FnOnce(&mut App) -> std::result::Result<(), Box<dyn std::error::Error>>>;
type Handler = Box<dyn Fn(&str) -> Option<ipc::Command>>;
#[derive(Default)]
pub struct Builder {
    setup: Option<Setup>,
    handler: Option<Handler>,
}
impl Builder {
    pub fn plugin(self, _: Plugin) -> Self {
        self
    }
    pub fn setup(mut self, f: impl FnOnce(&mut App) -> std::result::Result<(), Box<dyn std::error::Error>> + 'static) -> Self {
        self.setup = Some(Box::new(f));
        self
    }
    pub fn invoke_handler(mut self, f: impl Fn(&str) -> Option<ipc::Command> + 'static) -> Self {
        self.handler = Some(Box::new(f));
        self
    }
    pub fn build(self, _: Context) -> Result<Running> {
        Ok(Running(self))
    }
}

pub struct Running(Builder);
impl Running {
    /// Answers the page's commands until it closes: a command that isn't async runs here, in order, as Tauri's main
    /// thread does; an async one on a thread.
    pub fn run(self, f: impl Fn(&AppHandle, RunEvent)) {
        let mut app = AppHandle::default();
        if let Some(s) = self.0.setup {
            s(&mut app).expect("set up the app");
        }
        let handler = self.0.handler.expect("commands");
        tell("ready", &serde_json::Value::Null, &[]);
        let mut calls = Stream::new(0);
        loop {
            let b = match calls.read(-1) {
                Frame::Data(b) => b,
                Frame::Timeout => continue,
                Frame::Ended => return f(&app, RunEvent::Exit),
            };
            let Ok(c) = serde_json::from_slice::<serde_json::Value>(&b) else { continue };
            let (id, name) = (c["id"].clone(), c["cmd"].as_str().unwrap_or_default());
            let Some((run, own_thread)) = handler(name) else {
                reply(&id, Err(format!("unknown command {name}")));
                continue;
            };
            if own_thread {
                let app = app.clone();
                std::thread::spawn(move || reply(&id, run(&app, &c["args"])));
            } else {
                reply(&id, run(&app, &c["args"]));
            }
        }
    }
}

fn reply(id: &serde_json::Value, r: std::result::Result<ipc::Response, String>) {
    match r {
        Ok(r) => tell("reply", &serde_json::json!({ "id": id, "ok": true, "raw": r.raw }), &r.bytes),
        Err(e) => tell("reply", &serde_json::json!({ "id": id, "ok": false }), e.as_bytes()),
    }
}
