//! Imagenes del documento: cuales salen a la red y como se sirven las locales.
//!
//! Las locales no se cargan con `file://`: el motor web no las dejaria salir
//! del origen de la app, y abrir `file://` abriria tambien cualquier otro
//! archivo. Se piden por el protocolo `mdimg`, cuyo manejador solo entrega
//! archivos con extension de imagen.
//!
//! Las remotas se reescriben a `mdremote:<url>`. Ese esquema no esta en la
//! CSP, asi que el motor no hace ninguna peticion; la interfaz lo cambia por
//! la URL real solo si el usuario permite las imagenes de ese documento.

use std::path::{Path, PathBuf};

pub const LOCAL_SCHEME: &str = "mdimg";
pub const REMOTE_PREFIX: &str = "mdremote:";

const IMAGE_TYPES: &[(&str, &str)] = &[
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
    ("avif", "image/avif"),
    ("svg", "image/svg+xml"),
    ("bmp", "image/bmp"),
    ("ico", "image/x-icon"),
];

/// Tipo MIME de una imagen por su extension, o `None` si no es imagen.
pub fn image_mime(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    IMAGE_TYPES
        .iter()
        .find(|(e, _)| *e == ext)
        .map(|(_, mime)| *mime)
}

/// True si cargar `src` sale a la red: un esquema que no es de la maquina, o
/// una URL relativa al protocolo (`//cdn/x.png`).
pub fn is_remote(src: &str) -> bool {
    let src = src.trim();
    if src.starts_with("//") {
        return true;
    }
    match scheme(src) {
        Some(scheme) => !matches!(scheme.as_str(), "file" | "data"),
        None => false,
    }
}

/// Esquema de una URL en minusculas, si tiene uno. Una letra sola es una
/// unidad de Windows (`C:\...`), no un esquema.
fn scheme(url: &str) -> Option<String> {
    let (scheme, _) = url.split_once(':')?;
    let valid = scheme.len() > 1
        && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c));
    valid.then(|| scheme.to_ascii_lowercase())
}

/// Reescribe el `src` de una imagen para la vista. `None` deja el valor igual.
pub fn rewrite_src(src: &str, base_dir: Option<&Path>) -> Option<String> {
    let trimmed = src.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }
    if is_remote(trimmed) {
        let url = if trimmed.starts_with("//") {
            format!("https:{trimmed}")
        } else {
            trimmed.to_string()
        };
        return Some(format!("{REMOTE_PREFIX}{url}"));
    }
    let path = local_path(trimmed, base_dir?)?;
    Some(local_url(&path))
}

/// Ruta en disco de una referencia local: relativa al documento, absoluta o `file:`.
fn local_path(src: &str, base_dir: &Path) -> Option<PathBuf> {
    let raw = match scheme(src).as_deref() {
        Some("file") => file_url_path(&src[5..]),
        Some(_) => return None,
        None => src.to_string(),
    };
    // La consulta y el fragmento no son parte del nombre del archivo.
    let raw = raw.split(['?', '#']).next().unwrap_or("");
    let decoded = percent_decode(raw);
    let path = Path::new(&decoded);
    Some(if path.is_absolute() {
        path.to_path_buf()
    } else {
        base_dir.join(path)
    })
}

/// Ruta de una URL `file:` sin el esquema: `///a`, `//localhost/a` y `/a` dan `/a`.
pub fn file_url_path(rest: &str) -> String {
    match rest.strip_prefix("//") {
        Some(authority_and_path) => authority_and_path
            .strip_prefix("localhost")
            .unwrap_or(authority_and_path)
            .to_string(),
        None => rest.to_string(),
    }
}

/// URL del protocolo propio para una ruta absoluta.
pub fn local_url(path: &Path) -> String {
    format!("{LOCAL_SCHEME}://localhost{}", percent_encode_path(path))
}

fn percent_encode_path(path: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let mut out = String::new();
    for &byte in path.as_os_str().as_bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~/".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Decodifica `%XX`. Las secuencias invalidas quedan como estan.
pub fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
            if let Ok(byte) = u8::from_str_radix(hex, 16) {
                out.push(byte);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Ruta en disco que pide una URL de `mdimg`, solo si es una imagen.
pub fn path_from_local_url(url_path: &str) -> Option<PathBuf> {
    let path = PathBuf::from(percent_decode(url_path));
    (path.is_absolute() && image_mime(&path).is_some()).then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remotas() {
        assert!(is_remote("https://x/a.png"));
        assert!(is_remote("HTTP://x/a.png"));
        assert!(is_remote("//cdn/x.png"));
        assert!(!is_remote("data:image/png;base64,AA"));
        assert!(!is_remote("file:///tmp/a.png"));
        assert!(!is_remote("img/a.png"));
        assert!(!is_remote("C:\\a.png"));
    }

    #[test]
    fn remota_se_marca_para_no_cargarse() {
        assert_eq!(
            rewrite_src("https://x/a.png", None).unwrap(),
            "mdremote:https://x/a.png"
        );
        assert_eq!(
            rewrite_src("//cdn/a.png", None).unwrap(),
            "mdremote:https://cdn/a.png"
        );
    }

    #[test]
    fn local_relativa_al_documento() {
        let base = Path::new("/home/u/docs");
        assert_eq!(
            rewrite_src("img/a b.png", Some(base)).unwrap(),
            "mdimg://localhost/home/u/docs/img/a%20b.png"
        );
        assert_eq!(
            rewrite_src("/abs/x.svg", Some(base)).unwrap(),
            "mdimg://localhost/abs/x.svg"
        );
        assert_eq!(
            rewrite_src("file:///abs/x.svg", Some(base)).unwrap(),
            "mdimg://localhost/abs/x.svg"
        );
        assert_eq!(
            rewrite_src("ñ.png?v=2", Some(base)).unwrap(),
            "mdimg://localhost/home/u/docs/%C3%B1.png"
        );
        assert!(rewrite_src("data:image/png;base64,AA", Some(base)).is_none());
    }

    #[test]
    fn ida_y_vuelta_de_la_url_local() {
        let path = Path::new("/home/u/mis fotos/ñandú #1.png");
        let url = local_url(path);
        let url_path = url.strip_prefix("mdimg://localhost").unwrap();
        assert_eq!(path_from_local_url(url_path).unwrap(), path);
    }

    #[test]
    fn el_protocolo_solo_entrega_imagenes() {
        assert!(path_from_local_url("/home/u/.ssh/id_rsa").is_none());
        assert!(path_from_local_url("/etc/passwd").is_none());
        assert!(path_from_local_url("relativa.png").is_none());
        assert!(path_from_local_url("/x/A.PNG").is_some());
    }

    #[test]
    fn decodificacion_tolerante() {
        assert_eq!(percent_decode("a%2"), "a%2");
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("%zz"), "%zz");
    }
}
