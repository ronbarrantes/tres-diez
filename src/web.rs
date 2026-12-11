//! What the web version does differently: files are picked with the
//! browser's upload dialog and exports arrive as downloads. Same approach
//! as daw.

use std::sync::mpsc::Sender;

use eframe::egui;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

/// Hands a file to the browser to save, like a download.
pub fn download(name: &str, bytes: &[u8], mime: &str) -> Result<(), String> {
    let fail = |_| format!("Couldn't download {name}");
    let array = js_sys::Uint8Array::from(bytes);
    let parts = js_sys::Array::of1(&array);
    let options = web_sys::BlobPropertyBag::new();
    options.set_type(mime);
    let blob =
        web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &options).map_err(fail)?;
    let url = web_sys::Url::create_object_url_with_blob(&blob).map_err(fail)?;
    let document = web_sys::window()
        .and_then(|w| w.document())
        .ok_or("no document")?;
    let link: web_sys::HtmlAnchorElement =
        document.create_element("a").map_err(fail)?.unchecked_into();
    link.set_href(&url);
    link.set_download(name);
    // Some browsers only follow links that are on the page. The URL isn't
    // revoked: doing it right away can cancel the download.
    let body = document.body().ok_or("no page body")?;
    let _ = body.append_child(&link);
    // Click once the frame is done: the click passes through eframe's own
    // event handlers, which can't run while the app is updating.
    wasm_bindgen_futures::spawn_local(async move {
        link.click();
        link.remove();
    });
    Ok(())
}

/// Shows the browser's file picker; picked files arrive on `tx` as (name,
/// contents). Called right after a click or key, which browsers require.
pub fn pick(ctx: &egui::Context, tx: Sender<(String, Vec<u8>)>) {
    let Some(document) = web_sys::window().and_then(|w| w.document()) else {
        return;
    };
    let Ok(input) = document.create_element("input") else {
        return;
    };
    let input: web_sys::HtmlInputElement = input.unchecked_into();
    input.set_type("file");
    let accept: Vec<String> = crate::formats::EXTENSIONS
        .iter()
        .map(|e| format!(".{e}"))
        .collect();
    input.set_accept(&accept.join(","));
    input.set_multiple(true);
    let ctx = ctx.clone();
    let picked = input.clone();
    let on_change = Closure::<dyn FnMut()>::new(move || {
        let Some(files) = picked.files() else { return };
        for i in 0..files.length() {
            let Some(file) = files.get(i) else { continue };
            let (tx, ctx) = (tx.clone(), ctx.clone());
            wasm_bindgen_futures::spawn_local(async move {
                let Ok(buffer) = JsFuture::from(file.array_buffer()).await else {
                    return;
                };
                let bytes = js_sys::Uint8Array::new(&buffer).to_vec();
                let _ = tx.send((file.name(), bytes));
                ctx.request_repaint();
            });
        }
    });
    input.set_onchange(Some(on_change.as_ref().unchecked_ref()));
    // The input isn't on the page, so the handler lives as long as it does:
    // forgetting it leaks one small closure per pick.
    on_change.forget();
    input.click();
}

const STORE_KEY: &str = "tres-diez-scene";

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

/// Keeps the scene in the browser, so it's there next visit.
pub fn store(text: &str) -> Result<(), String> {
    storage()
        .ok_or("This browser doesn't keep data")?
        .set_item(STORE_KEY, text)
        .map_err(|_| {
            "The scene is too big for the browser to keep; save it with Ctrl+S".to_string()
        })
}

/// The scene kept last visit, if any.
pub fn load() -> Option<String> {
    storage()?.get_item(STORE_KEY).ok()?
}

const UNITS_KEY: &str = "tres-diez-units";

/// Remembers the chosen units for next visit.
pub fn store_units(unit: &str) {
    if let Some(s) = storage() {
        let _ = s.set_item(UNITS_KEY, unit);
    }
}

pub fn load_units() -> Option<String> {
    storage()?.get_item(UNITS_KEY).ok()?
}

/// If the app crashes, says so on the page (and in the console) with the
/// reason, instead of leaving a frozen picture.
pub fn show_crashes() {
    std::panic::set_hook(Box::new(|info| {
        let message = format!(
            "tres-diez {} stopped working:\n\n{info}\n\nReload the page to start again.",
            env!("CARGO_PKG_VERSION")
        );
        web_sys::console::error_1(&message.clone().into());
        let status = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.get_element_by_id("status"));
        if let Some(status) = status {
            status.set_text_content(Some(&message));
            let _ = status.set_attribute("class", "crashed");
        }
    }));
}

/// The canvas the app draws on, from `web/index.html`.
pub fn canvas() -> web_sys::HtmlCanvasElement {
    web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id("app"))
        .expect("the page has an #app canvas")
        .unchecked_into()
}
