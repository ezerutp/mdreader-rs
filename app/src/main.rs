//! Entrada de la app de escritorio.
//!
//! Levanta la ventana con la interfaz de `ui/`, registra el protocolo de
//! imagenes locales y expone los comandos de `commands`.

mod commands;
mod pdf;
mod protocol;
mod store;
mod watch;

use tauri::{Emitter, Manager};

fn main() {
    disable_dmabuf_renderer();
    let store = store::Store::open();
    let app = tauri::Builder::default()
        // Va primero: si ya hay una ventana abierta, los archivos se mandan
        // ahi como pestanas y esta segunda instancia termina sin abrir nada.
        .plugin(tauri_plugin_single_instance::init(|app, argv, cwd| {
            let paths = commands::paths_from_args(argv.into_iter().skip(1), std::path::Path::new(&cwd));
            let _ = app.emit("open-paths", paths);
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(store)
        .setup(|app| {
            app.manage(watch::Watcher::new(app.handle().clone()));
            Ok(())
        })
        .register_uri_scheme_protocol("mdimg", |_ctx, request| protocol::serve_image(request))
        .invoke_handler(tauri::generate_handler![
            commands::open_document,
            commands::initial_paths,
            commands::pick_files,
            commands::pick_folder,
            commands::list_folder,
            commands::resolve_link,
            commands::open_external,
            commands::open_path,
            commands::highlight_css,
            commands::set_title,
            commands::get_state,
            commands::set_prefs,
            commands::save_progress,
            commands::save_session,
            commands::forget_recent,
            commands::clear_recents,
            commands::watch_documents,
            commands::pick_pdf_path,
            commands::export_pdf,
            commands::save_document,
            commands::render_source,
            commands::set_remote_allowed,
        ])
        .build(tauri::generate_context!())
        .expect("no se pudo iniciar mdreader");

    app.run(|app, event| {
        // Lo que quedo en memoria desde la ultima escritura periodica.
        if let tauri::RunEvent::Exit = event {
            app.state::<std::sync::Arc<store::Store>>().flush();
        }
    });
}

/// Apaga el renderizador DMA-BUF de WebKitGTK salvo que el usuario ya decidio.
///
/// Con varios drivers (NVIDIA, algunas Intel bajo Wayland) WebKitGTK no logra
/// crear sus buffers GBM y la ventana queda vacia, sin ningun error visible.
/// El costo de apagarlo es despreciable para un lector, y tiene que hacerse
/// antes de que GTK arranque: despues ya no se lee la variable.
fn disable_dmabuf_renderer() {
    #[cfg(target_os = "linux")]
    if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }
}
