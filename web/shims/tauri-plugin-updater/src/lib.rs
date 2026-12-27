//! A web page is always the newest one its site has: the updater never finds anything.
use std::fmt;
use std::str::FromStr;

#[derive(Debug)]
pub struct Error(String);
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;

pub struct Url;
impl FromStr for Url {
    type Err = Error;
    fn from_str(_: &str) -> Result<Url> {
        Ok(Url)
    }
}

pub struct Builder;
impl Builder {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Builder {
        Builder
    }
    pub fn build(self) -> tauri::Plugin {
        tauri::Plugin
    }
}

pub struct RemoteRelease {
    pub version: semver::Version,
}
pub struct UpdaterBuilder;
impl UpdaterBuilder {
    pub fn endpoints(self, _: Vec<Url>) -> Result<Self> {
        Ok(self)
    }
    pub fn version_comparator(self, _: impl Fn(semver::Version, RemoteRelease) -> bool + Send + Sync + 'static) -> Self {
        self
    }
    pub fn build(self) -> Result<Updater> {
        Ok(Updater)
    }
}
pub struct Updater;
impl Updater {
    pub async fn check(&self) -> Result<Option<Update>> {
        Ok(None)
    }
}
pub struct Update {
    pub version: String,
}
impl Update {
    pub async fn download(&self, _: impl FnMut(usize, Option<u64>), _: impl FnOnce()) -> Result<Vec<u8>> {
        Err(Error("not in the browser".into()))
    }
    pub fn install(&self, _: &[u8]) -> Result<()> {
        Err(Error("not in the browser".into()))
    }
}
pub trait UpdaterExt {
    fn updater_builder(&self) -> UpdaterBuilder;
}
impl UpdaterExt for tauri::AppHandle {
    fn updater_builder(&self) -> UpdaterBuilder {
        UpdaterBuilder
    }
}
