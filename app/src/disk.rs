//! Files. On a computer they are files. In the browser there is no disk: settings go into its small store for this page, what the user opens or drops is
//! kept in memory under its name, the examples are built in, and saving means a download.
pub use here::*;

#[cfg(not(target_arch = "wasm32"))]
mod here {
    use std::path::{Path, PathBuf};
    pub fn read(p: &Path) -> Result<Vec<u8>, String> { std::fs::read(p).map_err(|e| e.to_string()) }
    pub fn size(p: &Path) -> u64 { std::fs::metadata(p).map_or(0, |m| m.len()) }
    /// First beside it, then in its place: a crash or a full disk never costs the older version.
    pub fn write(p: &Path, data: &[u8]) -> Result<(), String> {
        let mut near = p.as_os_str().to_owned(); near.push(".new"); let done = std::fs::write(&near, data).and_then(|_| std::fs::rename(&near, p));
        done.map_err(|e| { let _ = std::fs::remove_file(&near); e.to_string() })
    }
    /// A setting: its folder comes into being by itself, and nobody hears about it if it can't be kept.
    pub fn keep(p: &Path, text: &str) { if let Some(f) = p.parent() { let _ = std::fs::create_dir_all(f); } let _ = std::fs::write(p, text); }
    pub fn kept(p: &Path) -> Option<String> { std::fs::read_to_string(p).ok() }
    pub fn list(folder: &Path) -> Vec<PathBuf> { std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).collect() }
    /// Work that takes a moment, beside the painting.
    pub fn later(work: impl FnOnce() + Send + 'static) { std::thread::spawn(work); }
}

#[cfg(target_arch = "wasm32")]
mod here {
    use std::{collections::HashMap, path::{Path, PathBuf}, sync::Mutex};
    use wasm_bindgen::{JsCast, JsValue};
    static OPENED: Mutex<Option<HashMap<PathBuf, Vec<u8>>>> = Mutex::new(None);
    macro_rules! examples { ($($name:literal),*) => { &[$((concat!("examples/", $name), include_bytes!(concat!("../../examples/", $name)))),*] } }
    const BUILT_IN: &[(&str, &[u8])] = examples!("1 Cornell.json", "2 Stele.json", "3 Gallery.json", "4 Museum.json", "5 Shop.json", "6 Corridor.json", "7 Hall.json");

    fn store() -> Option<web_sys::Storage> { web_sys::window()?.local_storage().ok()? }
    pub fn read(p: &Path) -> Result<Vec<u8>, String> {
        if let Some((_, data)) = BUILT_IN.iter().find(|b| Path::new(b.0) == p) { return Ok(data.to_vec()); }
        OPENED.lock().unwrap().as_ref().and_then(|all| all.get(p).cloned()).ok_or("it is not there any more".into())
    }
    pub fn size(p: &Path) -> u64 { OPENED.lock().unwrap().as_ref().and_then(|all| all.get(p)).map_or(0, |d| d.len() as u64) }
    /// What came from the user: only the last file is kept.
    pub fn opened(p: &Path, data: Vec<u8>) { *OPENED.lock().unwrap() = Some(HashMap::from([(p.to_path_buf(), data)])); }
    pub fn write(p: &Path, data: &[u8]) -> Result<(), String> { let name = p.file_name().unwrap_or_default().to_string_lossy(); download(&name, data).map_err(|_| "the browser refused the download".into()) }
    fn download(name: &str, data: &[u8]) -> Result<(), JsValue> {
        let page = web_sys::window().and_then(|w| w.document()).ok_or(JsValue::NULL)?; let how = web_sys::BlobPropertyBag::new(); how.set_type("application/octet-stream");
        let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&js_sys::Array::of1(&js_sys::Uint8Array::from(data)), &how)?; let url = web_sys::Url::create_object_url_with_blob(&blob)?;
        let a: web_sys::HtmlAnchorElement = page.create_element("a")?.unchecked_into(); a.set_href(&url); a.set_download(name); a.click();
        let gone = wasm_bindgen::closure::Closure::once_into_js(move || { let _ = web_sys::Url::revoke_object_url(&url); });      // the browser needs it a moment longer
        web_sys::window().unwrap().set_timeout_with_callback_and_timeout_and_arguments_0(gone.unchecked_ref(), 60_000).map(|_| ())
    }
    pub fn keep(p: &Path, text: &str) { if let Some(s) = store() { let _ = s.set_item(&p.to_string_lossy(), text); } }
    pub fn kept(p: &Path) -> Option<String> { store()?.get_item(&p.to_string_lossy()).ok()? }
    pub fn list(folder: &Path) -> Vec<PathBuf> { BUILT_IN.iter().map(|b| PathBuf::from(b.0)).filter(|p| p.parent() == Some(folder)).collect() }
    pub fn later(work: impl FnOnce() + Send + 'static) { work(); }      // there is only one thread for the page
}
