//! Paste and drop of files on the page: the events, and the path from a file to an image fill.
//!
//! The rules are `meldframe-browser-io`'s ([`meldframe_browser_io::plan`] before the file is read, `read_bounded` and
//! `check_read` on its bytes, `of_answer` on the server's word); this module only listens, asks the app layer's selection, calls
//! the upload of `meldframe-net-web` and hands the result to the shell ([`meldframe_desktop::post`]). The selection is read when
//! the file arrives, so the image fills the shape that was selected then.

use meldframe_browser_io::{Refusal, of_answer, plan, read_bounded};
use meldframe_desktop::{Incoming, post, selected_nodes};
use meldframe_net_web::WebConfig;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::spawn_local;
use web_sys::{ClipboardEvent, DataTransfer, DragEvent, Element, Event, File, HtmlElement};

/// Whether the event is for a field that takes text, or for something another listener has already dealt with. A paste into an
/// input, a textarea (Rune's hidden one among them), a select or an element that can be edited is the field's, whatever the
/// clipboard holds, and a drag over such a field is the browser's to handle: neither is a file for the selected shape.
fn not_ours(event: &Event) -> bool {
    let editable = event.target().is_some_and(|target| {
        target.dyn_ref::<Element>().is_some_and(|element| {
            element
                .closest("input, textarea, select")
                .ok()
                .flatten()
                .is_some()
                || element
                    .dyn_ref::<HtmlElement>()
                    .is_some_and(HtmlElement::is_content_editable)
        })
    });
    editable || event.default_prevented()
}

/// Listen for a paste and a drop on the page. Called once, by the live entry: with no server there is nowhere to upload to.
pub(crate) fn install(config: WebConfig) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let listen = |name: &str, handler: Box<dyn FnMut(Event)>| {
        let closure = Closure::<dyn FnMut(Event)>::new(handler);
        let _ = window.add_event_listener_with_callback(name, closure.as_ref().unchecked_ref());
        closure.forget();
    };
    let paste_config = config.clone();
    listen(
        "paste",
        Box::new(move |event: Event| {
            if not_ours(&event) {
                return;
            }
            let transfer = event
                .dyn_ref::<ClipboardEvent>()
                .and_then(ClipboardEvent::clipboard_data);
            take(transfer, &paste_config);
        }),
    );
    // A drop is taken only where the browser is told it may be: the page does not navigate to a file that was dropped on it.
    listen(
        "dragover",
        Box::new(|event: Event| {
            if !not_ours(&event)
                && carries_files(
                    event
                        .dyn_ref::<DragEvent>()
                        .and_then(DragEvent::data_transfer),
                )
            {
                event.prevent_default();
            }
        }),
    );
    listen(
        "drop",
        Box::new(move |event: Event| {
            let transfer = event
                .dyn_ref::<DragEvent>()
                .and_then(DragEvent::data_transfer);
            if !not_ours(&event) && carries_files(transfer.clone()) {
                event.prevent_default();
                take(transfer, &config);
            }
        }),
    );
}

fn carries_files(transfer: Option<DataTransfer>) -> bool {
    transfer.is_some_and(|t| {
        (0..t.types().length()).any(|i| t.types().get(i).as_string().as_deref() == Some("Files"))
    })
}

/// The files of a paste or a drop, put through the rules and, when they pass, read, uploaded and handed to the shell. Text and
/// the like, with no file in it, is left alone: it is not for this.
fn take(transfer: Option<DataTransfer>, config: &WebConfig) {
    let Some(list) = transfer.and_then(|t| t.files()) else {
        return;
    };
    let files: Vec<File> = (0..list.length()).filter_map(|i| list.item(i)).collect();
    if files.is_empty() {
        return;
    }
    let claimed: Vec<Option<f64>> = files.iter().map(|f| Some(f.size())).collect();
    let selected = selected_nodes();
    if let Err(refusal) = plan(&claimed, selected.len()) {
        post(Incoming::Notice(refusal.words()));
        return;
    }
    let (node, file, config) = (selected[0].clone(), files[0].clone(), config.clone());
    spawn_local(async move {
        let outcome = upload(&file, &config).await;
        post(match outcome {
            Ok(asset_id) => Incoming::Fill { node, asset_id },
            Err(refusal) => Incoming::Notice(refusal.words()),
        });
    });
}

/// Read the file (at most one byte past the limit, counted) and upload it; the id of the asset, or why not.
async fn upload(file: &File, config: &WebConfig) -> Result<String, Refusal> {
    let bytes = read_bounded(file).await?;
    let (status, body) = meldframe_net_web::upload(config, &bytes)
        .await
        .map_err(|_| Refusal::NotAnswered)?;
    of_answer(status, &body)
}
