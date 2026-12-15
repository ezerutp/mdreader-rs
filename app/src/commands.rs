//! Comandos que la interfaz llama con `invoke`.
//!
//! Todo lo que toca el disco, la red o el sistema pasa por aca, del lado de
//! Rust: la interfaz no tiene permisos de plugins (`core:default` solamente),
//! asi que un documento que lograra ejecutar JS tampoco podria abrir archivos
//! ni lanzar programas por su cuenta.

use std::fs;
use std::path::{Path, PathBuf};

use mdreader_core::folder::{self, Entry};
use mdreader_core::links::{self, LinkTarget};
use mdreader_core::{highlight, render_with, RenderResult};
use serde::Serialize;
use tauri::{AppHandle, WebviewWindow};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

/// Un `.md` mas grande que esto casi seguro no es un documento para leer.
const MAX_DOCUMENT_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Serialize)]
pub struct Document {
    pub path: PathBuf,
    pub name: String,
    pub dir: PathBuf,
    /// False si el archivo no era UTF-8 valido y se reemplazaron bytes.
    pub utf8: bool,
    pub render: RenderResult,
}

/// Lee y renderiza un documento.
#[tauri::command]
pub fn open_document(path: String) -> Result<Document, String> {
    let path = fs::canonicalize(&path).map_err(|e| format!("No se pudo abrir {path}: {e}"))?;
    let meta = fs::metadata(&path).map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err(format!("{} no es un archivo", path.display()));
    }
    if meta.len() > MAX_DOCUMENT_BYTES {
        return Err(format!("{} pesa demasiado para abrirlo como documento", path.display()));
    }

    let bytes = fs::read(&path).map_err(|e| e.to_string())?;
    let (text, utf8) = match String::from_utf8(bytes) {
        Ok(text) => (text, true),
        Err(err) => (String::from_utf8_lossy(err.as_bytes()).into_owned(), false),
    };
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);

    let dir = path.parent().unwrap_or(Path::new("/")).to_path_buf();
    let render = render_with(text, Some(&dir));
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    Ok(Document { path, name, dir, utf8, render })
}

/// Archivos pasados por linea de comandos, ya resueltos contra el directorio actual.
#[tauri::command]
pub fn initial_paths() -> Vec<PathBuf> {
    std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .filter(|p| !p.to_string_lossy().starts_with('-'))
        .filter_map(|p| fs::canonicalize(p).ok())
        .filter(|p| p.is_file())
        .collect()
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
