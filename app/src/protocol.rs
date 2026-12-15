//! Protocolo `mdimg`: entrega las imagenes locales de los documentos.
//!
//! Solo responde archivos con extension de imagen, asi que no sirve para leer
//! otra cosa del disco aunque un documento arme la URL a mano. Los SVG van con
//! una CSP que les prohibe todo: dentro de un `<img>` el motor ya no corre sus
//! scripts, pero la cabecera lo garantiza si alguien los abre de otra forma.

use std::fs;

use mdreader_core::images::{image_mime, path_from_local_url};
use tauri::http::{header, Request, Response, StatusCode};

pub fn serve_image(request: Request<Vec<u8>>) -> Response<Vec<u8>> {
    let Some(path) = path_from_local_url(request.uri().path()) else {
        return status(StatusCode::FORBIDDEN);
    };
    let Ok(bytes) = fs::read(&path) else {
        return status(StatusCode::NOT_FOUND);
    };
    Response::builder()
        .header(header::CONTENT_TYPE, image_mime(&path).unwrap_or("application/octet-stream"))
        .header("X-Content-Type-Options", "nosniff")
        .header(header::CONTENT_SECURITY_POLICY, "default-src 'none'; style-src 'unsafe-inline'")
        .header(header::CACHE_CONTROL, "no-cache")
        .body(bytes)
        .unwrap_or_else(|_| status(StatusCode::INTERNAL_SERVER_ERROR))
}

fn status(code: StatusCode) -> Response<Vec<u8>> {
    Response::builder().status(code).body(Vec::new()).expect("respuesta vacia valida")
}
