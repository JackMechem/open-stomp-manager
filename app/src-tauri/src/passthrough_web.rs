//! Passthrough in the browser build (web/): the page plays the audio itself (web/host/audio.ts) and answers these
//! commands before they get here. This stands in for passthrough.rs, whose audio library has no browser side.

use serde::Serialize;

#[derive(Serialize, Debug)]
pub struct Devices {}

#[derive(Serialize, Clone, Debug, Default)]
pub struct PassState {
    pub running: bool,
}

const HERE: &str = "The page plays the audio.";

pub fn devices() -> Result<Devices, String> {
    Err(HERE.into())
}

pub struct Engine;

impl Engine {
    pub fn new(_: impl Fn(&PassState) + Send + Sync + 'static) -> Engine {
        Engine
    }
    pub fn state(&self) -> PassState {
        PassState::default()
    }
    pub fn start(&self, _: String, _: String, _: f64) -> Result<PassState, String> {
        Err(HERE.into())
    }
    pub fn stop(&self) {}
    pub fn set_volume(&self, _: f64) {}
}
