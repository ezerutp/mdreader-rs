//! Exportacion del documento a PDF con WebKitGTK.
//!
//! Usa `WebKitPrintOperation` con el backend de archivo de GTK para imprimir
//! sin dialogo de impresion. El nombre de la impresora virtual esta traducido
//! por GTK, asi que se pide con gettext; la salida va por `output-uri` porque
//! GTK 3 ignora `output-file`. La operacion es asincrona y avisa con senales
//! cuando termina, por eso el comando espera el resultado en un hilo aparte.

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use tauri::WebviewWindow;
use webkit2gtk::PrintOperationExt;

const PRINT_TIMEOUT: Duration = Duration::from_secs(120);
const A4_WIDTH_MM: f64 = 210.0;
const A4_HEIGHT_MM: f64 = 297.0;
const MARGIN_MM: f64 = 15.0;

#[derive(Serialize)]
pub struct PdfExport {
    pub pages: usize,
    pub size: String,
}

type SharedSender = Arc<Mutex<Option<mpsc::Sender<Result<(), String>>>>>;

pub async fn export(window: WebviewWindow, path: PathBuf) -> Result<PdfExport, String> {
    let has_pdf_ext = path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
    if !has_pdf_ext {
        return Err("El archivo de salida debe terminar en .pdf".into());
    }

    let (tx, rx) = mpsc::channel::<Result<(), String>>();
    let shared: SharedSender = Arc::new(Mutex::new(Some(tx)));
    let output = path.clone();
    window
        .with_webview(move |webview| start_print(webview.inner(), &output, shared))
        .map_err(|e| format!("No se pudo preparar la impresion: {e}"))?;

    let outcome = tauri::async_runtime::spawn_blocking(move || rx.recv_timeout(PRINT_TIMEOUT))
        .await
        .map_err(|e| format!("No se pudo esperar la impresion: {e}"))?;
    match outcome {
        Ok(Ok(())) => {}
        Ok(Err(err)) => return Err(err),
        Err(mpsc::RecvTimeoutError::Timeout) => return Err("La exportacion a PDF tardo demasiado".into()),
        Err(mpsc::RecvTimeoutError::Disconnected) => return Err("La exportacion a PDF se cancelo".into()),
    }

    let bytes = fs::read(&path).map_err(|e| format!("No se pudo leer el PDF exportado: {e}"))?;
    let pages = count_pages(&bytes);
    if pages == 0 {
        return Err("El PDF exportado quedo vacio".into());
    }
    Ok(PdfExport { pages, size: "A4".into() })
}

fn start_print(view: webkit2gtk::WebView, output: &Path, tx: SharedSender) {
    let uri = match gtk::glib::filename_to_uri(output, None) {
        Ok(uri) => uri,
        Err(err) => {
            send_result(&tx, Err(err.to_string()));
            return;
        }
    };
    let printer = gtk::glib::dgettext(Some("gtk30"), "Print to File");
    let paper = gtk::PaperSize::new_custom("a4", "A4", A4_WIDTH_MM, A4_HEIGHT_MM, gtk::Unit::Mm);

    let settings = gtk::PrintSettings::new();
    settings.set_printer(&printer);
    settings.set("output-uri", Some(uri.as_str()));
    settings.set("output-file-format", Some("pdf"));
    settings.set_paper_size(&paper);
    settings.set_orientation(gtk::PageOrientation::Portrait);
    settings.set_scale(1.0);
    settings.set_use_color(true);

    let setup = gtk::PageSetup::new();
    setup.set_paper_size_and_default_margins(&paper);
    setup.set_top_margin(MARGIN_MM, gtk::Unit::Mm);
    setup.set_bottom_margin(MARGIN_MM, gtk::Unit::Mm);
    setup.set_left_margin(MARGIN_MM, gtk::Unit::Mm);
    setup.set_right_margin(MARGIN_MM, gtk::Unit::Mm);
    setup.set_orientation(gtk::PageOrientation::Portrait);

    let operation = webkit2gtk::PrintOperation::new(&view);
    operation.set_print_settings(&settings);
    operation.set_page_setup(&setup);

    // La operacion se queda viva mientras imprime; el primer aviso corta el ciclo.
    let keep: Rc<RefCell<Option<webkit2gtk::PrintOperation>>> = Rc::new(RefCell::new(None));
    let keep_finished = Rc::clone(&keep);
    let tx_finished = Arc::clone(&tx);
    operation.connect_finished(move |_| {
        *keep_finished.borrow_mut() = None;
        send_result(&tx_finished, Ok(()));
    });
    let keep_failed = Rc::clone(&keep);
    let tx_failed = Arc::clone(&tx);
    operation.connect_failed(move |_, err| {
        *keep_failed.borrow_mut() = None;
        send_result(&tx_failed, Err(err.message().to_string()));
    });
    *keep.borrow_mut() = Some(operation.clone());
    operation.print();
}

fn send_result(tx: &SharedSender, result: Result<(), String>) {
    let sender = tx.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(sender) = sender {
        let _ = sender.send(result);
    }
}

/// Cuenta objetos de pagina del PDF que genera Skia; `/Type /Pages` es el arbol.
fn count_pages(bytes: &[u8]) -> usize {
    let needle = b"/Type /Page";
    let mut count = 0;
    let mut i = 0;
    while i + needle.len() <= bytes.len() {
        if &bytes[i..i + needle.len()] == needle {
            if bytes.get(i + needle.len()) != Some(&b's') {
                count += 1;
            }
            i += needle.len();
        } else {
            i += 1;
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuenta_paginas_y_no_el_arbol() {
        let pdf = b"<< /Type /Pages /Count 2 >> << /Type /Page >> << /Type /Page /Contents 4 0 R >>";
        assert_eq!(count_pages(pdf), 2);
        assert_eq!(count_pages(b"%PDF-1.4 vacio"), 0);
    }
}
