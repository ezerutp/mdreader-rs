//! Renderiza un archivo y muestra el HTML y los datos del documento.
//!
//! `cargo run -p mdreader-core --example render -- archivo.md`

fn main() {
    let path = std::env::args().nth(1).expect("uso: render <archivo.md>");
    let markdown = std::fs::read_to_string(&path).expect("no se pudo leer el archivo");
    let result = mdreader_core::render(&markdown);
    println!("{}", result.html);
    eprintln!(
        "titulo: {:?} · {} encabezados · {} palabras · {} min · math: {} · mermaid: {} · remotas: {}",
        result.title,
        result.headings.len(),
        result.words,
        result.reading_minutes,
        result.has_math,
        result.has_mermaid,
        result.remote_images
    );
}
