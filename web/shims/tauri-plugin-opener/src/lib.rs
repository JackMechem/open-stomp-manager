//! Links open in a new tab; a "folder" is the page's list of its files; showing a file downloads it.
use std::path::Path;

pub type Error = String;

pub fn open_url<P: AsRef<str>, S: Into<String>>(url: P, _: Option<S>) -> Result<(), Error> {
    webhost::ask("open_url", &serde_json::json!(url.as_ref()), &[]).map(|_| ())
}
pub fn open_path<P: AsRef<Path>, S: Into<String>>(path: P, _: Option<S>) -> Result<(), Error> {
    webhost::tell("open_folder", &serde_json::json!(path.as_ref()), &[]);
    Ok(())
}
pub fn reveal_item_in_dir<P: AsRef<Path>>(path: P) -> Result<(), Error> {
    webhost::tell("download", &serde_json::json!(path.as_ref()), &[]);
    Ok(())
}
