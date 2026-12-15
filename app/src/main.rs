//! Entrada de la app de escritorio.
//!
//! Por ahora solo levanta la ventana con la interfaz de `ui/`. Los comandos
//! que leen archivos y renderizan llegan con el nucleo (`mdreader-core`).

fn main() {
    disable_dmabuf_renderer();
    tauri::Builder::default()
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
