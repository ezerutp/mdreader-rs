//! Comandos que la interfaz llama con `invoke`.
//!
//! Todo lo que toca el disco, la red o el sistema pasa por aca, del lado de
//! Rust: la interfaz no tiene permisos de plugins (`core:default` solamente),
//! asi que un documento que lograra ejecutar JS tampoco podria abrir archivos
//! ni lanzar programas por su cuenta.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use mdreader_core::folder::{self, Entry};
use mdreader_core::links::{self, LinkTarget};
use mdreader_core::state::{Prefs, Session};
use mdreader_core::{highlight, render_with, RenderResult};
use serde::Serialize;
use tauri::{AppHandle, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

use crate::store::{self, StartupState, Store};
use crate::watch::Watcher;

/// Un `.md` mas grande que esto casi seguro no es un documento para leer.
const MAX_DOCUMENT_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Serialize)]
pub struct Document {
    pub path: PathBuf,
    pub name: String,
    pub dir: PathBuf,
    /// False si el archivo no era UTF-8 valido y se reemplazaron bytes.
    pub utf8: bool,
    /// Donde habia quedado la lectura, de 0 a 1.
    pub progress: f64,
    /// Texto original, para el modo edicion.
    pub source: String,
    /// Si este documento ya tiene permiso para cargar imagenes remotas.
    pub remote_allowed: bool,
    pub render: RenderResult,
}

fn load_document(store: &Store, path: &Path, record: bool) -> Result<Document, String> {
    let meta = fs::metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err(format!("{} no es un archivo", path.display()));
    }
    if meta.len() > MAX_DOCUMENT_BYTES {
        return Err(format!("{} pesa demasiado para abrirlo como documento", path.display()));
    }

    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    let (text, utf8) = match String::from_utf8(bytes) {
        Ok(text) => (text, true),
        Err(err) => (String::from_utf8_lossy(err.as_bytes()).into_owned(), false),
    };
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);

    let dir = path.parent().unwrap_or(Path::new("/")).to_path_buf();
    let render = render_with(text, Some(&dir));
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let progress = if record { store::record_open(store, path) } else { store.read(|s| s.progress(path)) };
    let remote_allowed = store.read(|s| s.remote_allowed(path));
    Ok(Document {
        path: path.to_path_buf(),
        name,
        dir,
        utf8,
        progress,
        source: text.to_string(),
        remote_allowed,
        render,
    })
}

/// Lee y renderiza un documento. Con `record` cuenta como abierto (recientes);
/// la recarga en vivo no lo pide.
///
/// Es async para que un documento grande no bloquee el hilo de la ventana.
#[tauri::command]
pub async fn open_document(store: State<'_, Arc<Store>>, path: String, record: Option<bool>) -> Result<Document, String> {
    let path = fs::canonicalize(&path).map_err(|e| format!("No se pudo abrir {path}: {e}"))?;
    load_document(&store, &path, record.unwrap_or(true))
}

/// Guarda el texto editado y devuelve el documento ya renderizado.
#[tauri::command]
pub async fn save_document(store: State<'_, Arc<Store>>, path: String, content: String) -> Result<Document, String> {
    let path = fs::canonicalize(&path).map_err(|e| format!("No se pudo guardar {path}: {e}"))?;
    let meta = fs::metadata(&path).map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err(format!("{} no es un archivo", path.display()));
    }
    fs::write(&path, content.as_bytes()).map_err(|e| format!("No se pudo guardar {}: {e}", path.display()))?;
    load_document(&store, &path, false)
}

/// Renderiza un texto que todavia no se guardo, para la vista previa del editor.
#[tauri::command]
pub async fn render_source(path: String, source: String) -> RenderResult {
    let dir = Path::new(&path).parent().map(Path::to_path_buf);
    render_with(&source, dir.as_deref())
}

/// Recuerda si un documento puede cargar imagenes remotas.
#[tauri::command]
pub fn set_remote_allowed(store: State<'_, Arc<Store>>, path: PathBuf, allowed: bool) {
    store.update(|s| s.set_remote_allowed(&path, allowed));
}

/// Archivos pasados por linea de comandos, ya resueltos contra el directorio actual.
#[tauri::command]
pub fn initial_paths() -> Vec<PathBuf> {
    let cwd = std::env::current_dir().unwrap_or_default();
    paths_from_args(std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()), &cwd)
}

/// Resuelve argumentos de linea de comandos contra `cwd`. Tambien la usa la
/// instancia unica con los argumentos de la segunda invocacion, que trae su
/// propio directorio de trabajo.
pub fn paths_from_args(args: impl IntoIterator<Item = String>, cwd: &Path) -> Vec<PathBuf> {
    args.into_iter()
        .filter(|a| !a.starts_with('-'))
        .map(|a| a.strip_prefix("file://").map(String::from).unwrap_or(a))
        .filter_map(|a| fs::canonicalize(cwd.join(a)).ok())
        .filter(|p| p.is_file())
        .collect()
}

/// Preferencias, pestanas de la ultima sesion y recientes.
#[tauri::command]
pub fn get_state(store: State<'_, Arc<Store>>) -> StartupState {
    store::startup(&store)
}

#[tauri::command]
pub fn set_prefs(store: State<'_, Arc<Store>>, prefs: Prefs) {
    store.update(|s| s.prefs = prefs);
}

#[tauri::command]
pub fn save_progress(store: State<'_, Arc<Store>>, path: PathBuf, progress: f64) {
    store.update(|s| s.set_progress(&path, progress));
}

#[tauri::command]
pub fn save_session(store: State<'_, Arc<Store>>, tabs: Vec<PathBuf>, active: usize) {
    store.update(|s| s.session = Session { tabs, active });
}

#[tauri::command]
pub fn forget_recent(store: State<'_, Arc<Store>>, path: PathBuf) {
    store.update(|s| s.forget(&path));
}

#[tauri::command]
pub fn clear_recents(store: State<'_, Arc<Store>>) {
    store.update(|s| s.clear_recents());
}

/// Documentos que se vigilan para la recarga en vivo. False si no hay
/// vigilante (sin inotify, por ejemplo).
#[tauri::command]
pub fn watch_documents(watcher: State<'_, Watcher>, paths: Vec<PathBuf>) -> bool {
    watcher.set(paths)
}

/// Dialogo para elegir uno o varios documentos.
#[tauri::command]
pub async fn pick_files(app: AppHandle, start_dir: Option<PathBuf>) -> Vec<PathBuf> {
    let mut dialog = app
        .dialog()
        .file()
        .set_title("Abrir documento")
        .add_filter("Markdown", &["md", "markdown", "mdown", "mkd", "mkdn"])
        .add_filter("Todos los archivos", &["*"]);
    if let Some(dir) = start_dir.filter(|d| d.is_dir()) {
        dialog = dialog.set_directory(dir);
    }
    dialog
        .blocking_pick_files()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|f| f.into_path().ok())
        .collect()
}

/// Dialogo para elegir una carpeta.
#[tauri::command]
pub async fn pick_folder(app: AppHandle, start_dir: Option<PathBuf>) -> Option<PathBuf> {
    let mut dialog = app.dialog().file().set_title("Abrir carpeta");
    if let Some(dir) = start_dir.filter(|d| d.is_dir()) {
        dialog = dialog.set_directory(dir);
    }
    dialog.blocking_pick_folder().and_then(|f| f.into_path().ok())
}

/// Dialogo para elegir donde guardar el PDF, por defecto junto al documento.
#[tauri::command]
pub async fn pick_pdf_path(app: AppHandle, default_path: PathBuf) -> Option<PathBuf> {
    let name = default_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "documento.pdf".into());
    let mut dialog = app
        .dialog()
        .file()
        .set_title("Exportar a PDF")
        .add_filter("PDF", &["pdf"])
        .set_file_name(name);
    if let Some(dir) = default_path.parent().filter(|d| d.is_dir()) {
        dialog = dialog.set_directory(dir);
    }
    let mut path = dialog.blocking_save_file().and_then(|f| f.into_path().ok())?;
    let has_pdf_ext = path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
    if !has_pdf_ext {
        path.set_extension("pdf");
    }
    Some(path)
}

/// Exporta la pestana activa a PDF con WebKitGTK.
#[tauri::command]
pub async fn export_pdf(window: WebviewWindow, path: PathBuf) -> Result<crate::pdf::PdfExport, String> {
    crate::pdf::export(window, path).await
}

/// Documentos de una carpeta, para el panel lateral.
#[tauri::command]
pub async fn list_folder(dir: PathBuf) -> Vec<Entry> {
    folder::list(&dir)
}

/// A donde lleva un link del documento `from`.
#[tauri::command]
pub fn resolve_link(from: PathBuf, href: String) -> LinkTarget {
    links::resolve(&from, &href)
}

/// Abre una pagina web o un correo con la aplicacion del sistema.
#[tauri::command]
pub fn open_external(app: AppHandle, url: String) -> Result<(), String> {
    let lower = url.to_ascii_lowercase();
    if !["http://", "https://", "mailto:"].iter().any(|p| lower.starts_with(p)) {
        return Err("Solo se abren links web y de correo".into());
    }
    app.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())
}

/// Abre un archivo local que no es Markdown con la aplicacion del sistema.
///
/// Nunca un ejecutable ni un lanzador: un documento descargado no puede
/// convertir un clic en un link en correr un programa.
#[tauri::command]
pub fn open_path(app: AppHandle, path: PathBuf) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let meta = fs::metadata(&path).map_err(|e| e.to_string())?;
    let launcher = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| ["desktop", "sh", "appimage", "run", "bin", "exe", "jar"].contains(&e.to_ascii_lowercase().as_str()));
    if meta.is_file() && (meta.permissions().mode() & 0o111 != 0 || launcher) {
        return Err(format!("{} es ejecutable: no se abre desde un documento", path.display()));
    }
    app.opener().open_path(path.to_string_lossy(), None::<&str>).map_err(|e| e.to_string())
}

/// Estilos del codigo coloreado, para los dos temas.
#[tauri::command]
pub fn highlight_css() -> String {
    highlight::css()
}

#[tauri::command]
pub fn set_title(window: WebviewWindow, title: String) -> Result<(), String> {
    window.set_title(&title).map_err(|e| e.to_string())
}
