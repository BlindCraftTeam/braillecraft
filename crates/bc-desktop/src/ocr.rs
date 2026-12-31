//! The PDF import with text recognition (bc_core::pdf_import::ocr, plan line D10): the ocrs models from the program's
//! models folder, loaded the first time a scanned page needs them and kept. The import runs on its own thread; while
//! it reads scanned pages, a progress window says which page and offers Cancel.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use bc_core::import_chain::Recipe;
use bc_core::pdf_import::{self, Imported};
use wxdragon::prelude::*;


/// The engine, loaded once.
fn engine() -> Result<Arc<bc_ocr::Ocr>, String> {
    static ENGINE: OnceLock<Result<Arc<bc_ocr::Ocr>, String>> = OnceLock::new();
    ENGINE
        .get_or_init(|| match crate::resource_dir("models", "../../target/ocr-models", bc_ocr::DETECTION_MODEL) {
            Some(dir) => bc_ocr::load_dir(&dir).map(Arc::new),
            None => Err("its model files are not installed with BrailleCraft (reinstall BrailleCraft).".into()),
        })
        .clone()
}

/// Imports a PDF, or a picture file as a scanned PDF (plan line D14), with the Global PDF Options and `styles`, reading
/// scanned pages, and says the notice (which pages were read by text recognition) when there is one. The text then goes
/// through the PDF recipe with the Word importer's settings for `template`.
pub fn import_pdf(bytes: &[u8], styles: &[String], template: &str) -> Result<String, String> {
    let settings = crate::pdf_options::PdfSettings::load();
    let opts = settings.options();
    let script = settings.script.trim();
    if !script.is_empty() && !bc_core::filekind::is_picture(bytes) {
        let text = crate::macros::pdf_script(std::path::Path::new(script), bytes, &opts, styles);
        // What the script logged with the program's wx_log.
        crate::macros::show_log();
        return finish(&text?, template);
    }
    let (bytes, styles) = (bytes.to_vec(), styles.to_vec());
    enum Event {
        Page(usize, usize),
        Done(Result<Imported, String>),
    }
    let (tx, rx) = channel::<Event>();
    let stop = Arc::new(AtomicBool::new(false));
    let halt = stop.clone();
    std::thread::spawn(move || {
        let tell = tx.clone();
        let bytes = match bc_core::filekind::is_picture(&bytes).then(|| bc_ocr::picture::to_pdf(&bytes)) {
            Some(Ok(pdf)) => pdf,
            Some(Err(e)) => {
                let _ = tx.send(Event::Done(Err(e)));
                return;
            }
            None => bytes,
        };
        let mut reader = bc_ocr::reader(&bytes, engine);
        let r = pdf_import::import_with(&bytes, &opts, &styles, Some(&mut reader), &mut |n, of| {
            let _ = tell.send(Event::Page(n, of));
            !halt.load(Ordering::Relaxed)
        });
        let _ = tx.send(Event::Done(r));
    });
    let mut progress: Option<ProgressDialog> = None;
    let outcome = loop {
        match rx.recv_timeout(Duration::from_millis(100)) {
            // The last call (every page read) takes the window to its maximum, where AutoHide hides it.
            Ok(Event::Page(n, of)) => {
                let text = if n < of { bc_core::tr!("Reading page {} of {} scanned pages (text recognition)...", n + 1, of) } else { bc_core::tr!("Laying out the text...") };
                let p = progress.get_or_insert_with(|| {
                    ProgressDialog::builder(&crate::dlg::over(), &bc_core::tr!("Reading scanned pages"), &text, of.max(1) as i32)
                        .with_style(ProgressDialogStyle::AppModal | ProgressDialogStyle::CanAbort | ProgressDialogStyle::AutoHide | ProgressDialogStyle::RemainingTime)
                        .build()
                });
                if !p.update(n.min(of) as i32, Some(&text)) {
                    stop.store(true, Ordering::Relaxed);
                }
            }
            Ok(Event::Done(r)) => break r,
            Err(RecvTimeoutError::Timeout) => {
                if let Some(p) = &progress {
                    if !p.update(p.get_value(), None) {
                        stop.store(true, Ordering::Relaxed);
                    }
                }
            }
            Err(RecvTimeoutError::Disconnected) => break Err(bc_core::mark!("The PDF could not be read.").into()),
        }
    };
    if let Some(p) = progress {
        crate::wait::close(p);
    }
    let imported = outcome?;
    if let Some(notice) = imported.ocr.notice() {
        crate::commands::message(&notice);
    }
    finish(&imported.text, template)
}

/// The text a PDF gave, through the steps after its reading.
fn finish(text: &str, template: &str) -> Result<String, String> {
    let recipe = Recipe::Pdf(crate::commands::word_options(template), crate::settings_store::load_unknown_characters());
    let got = bc_core::import_chain::run(text.as_bytes(), &recipe, &crate::translation::import_files()?);
    if !got.errors.is_empty() {
        crate::commands::message(&got.errors.join("\n"));
    }
    Ok(bc_core::internal::decode(&got.text))
}
