//! Entrada de la app de escritorio.
//!
//! Levanta la ventana con la interfaz de `ui/`, registra el protocolo de
//! imagenes locales y expone los comandos de `commands`.

mod commands;
mod protocol;

fn main() {
    disable_dmabuf_renderer();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .register_uri_scheme_protocol("mdimg", |_ctx, request| protocol::serve_image(request))
        .invoke_handler(tauri::generate_handler![
            commands::open_document,
            commands::initial_paths,
            commands::pick_files,
            commands::list_folder,
            commands::resolve_link,
            commands::open_external,
            commands::open_path,
            commands::highlight_css,
            commands::set_title,
        ])
        .run(tauri::generate_context!())
        .expect("no se pudo iniciar mdreader");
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
