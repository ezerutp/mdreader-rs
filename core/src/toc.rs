//! Encabezados, anclas y arbol del indice.
//!
//! El indice se arma en el mismo recorrido que el render (ver `render.rs`):
//! asi el `id` del HTML y el ancla del indice no pueden divergir, y no hace
//! falta parsear el HTML despues para encontrar los headings.

use std::collections::HashMap;

use serde::Serialize;
use unicode_normalization::char::is_combining_mark;
use unicode_normalization::UnicodeNormalization;

/// Un encabezado del documento, ya con su ancla asignada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Heading {
    pub level: u8,
    pub text: String,
    pub anchor: String,
}

/// Nodo del arbol del indice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TocNode {
    #[serde(flatten)]
    pub heading: Heading,
    pub children: Vec<TocNode>,
}

/// Convierte el texto de un heading en un ancla estable.
///
/// Se descartan los diacriticos para que "Instalación" e "Instalacion" den la
/// misma ancla: los links `#instalacion` escritos a mano siguen funcionando.
pub fn slugify(text: &str) -> String {
    let ascii: String = text.nfkd().filter(|c| !is_combining_mark(*c)).collect();
    let mut slug = String::with_capacity(ascii.len());
    let mut pending_dash = false;
    for c in ascii.trim().chars() {
        if c.is_alphanumeric() || c == '_' {
            if pending_dash && !slug.is_empty() {
                slug.push('-');
            }
            pending_dash = false;
            slug.extend(c.to_lowercase());
        } else if c.is_whitespace() || c == '-' {
            pending_dash = true;
        }
    }
    if slug.is_empty() {
        "section".to_string()
    } else {
        slug
    }
}

/// Reparte anclas unicas dentro de un documento.
///
/// Dos headings iguales ("Ejemplo", "Notas") son comunes: el segundo recibe
/// `-1`, el tercero `-2`, igual que GitHub.
#[derive(Default)]
pub struct SlugAllocator {
    counts: HashMap<String, usize>,
}

impl SlugAllocator {
    pub fn allocate(&mut self, text: &str) -> String {
        let base = slugify(text);
        let seen = self.counts.entry(base.clone()).or_insert(0);
        let anchor = if *seen == 0 {
            base
        } else {
            format!("{base}-{seen}")
        };
        *seen += 1;
        anchor
    }
}

/// Anida los headings por nivel.
///
/// Tolera documentos que arrancan en h2 o saltan niveles (h1 -> h3): el salto
/// no inventa niveles intermedios, el h3 cuelga directo del h1.
pub fn build_tree(headings: &[Heading]) -> Vec<TocNode> {
    fn attach(nodes: &mut Vec<TocNode>, node: TocNode) {
        if let Some(last) = nodes.last_mut() {
            if last.heading.level < node.heading.level {
                attach(&mut last.children, node);
                return;
            }
        }
        nodes.push(node);
    }

    let mut roots = Vec::new();
    for heading in headings {
        attach(
            &mut roots,
            TocNode {
                heading: heading.clone(),
                children: Vec::new(),
            },
        );
    }
    roots
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(level: u8, text: &str) -> Heading {
        Heading {
            level,
            text: text.into(),
            anchor: slugify(text),
        }
    }

    #[test]
    fn slug_sin_tildes() {
        assert_eq!(slugify("Instalación rápida"), "instalacion-rapida");
        assert_eq!(slugify("¿Qué hace?"), "que-hace");
        assert_eq!(slugify("  C++ / Rust  "), "c-rust");
        assert_eq!(slugify("!!!"), "section");
    }

    #[test]
    fn anclas_duplicadas() {
        let mut a = SlugAllocator::default();
        assert_eq!(a.allocate("Notas"), "notas");
        assert_eq!(a.allocate("Notas"), "notas-1");
        assert_eq!(a.allocate("Notas"), "notas-2");
    }

    #[test]
    fn arbol_tolera_saltos() {
        let tree = build_tree(&[h(2, "a"), h(4, "b"), h(3, "c"), h(1, "d"), h(2, "e")]);
        assert_eq!(tree.len(), 2);
        assert_eq!(tree[0].children.len(), 2);
        assert_eq!(tree[0].children[0].heading.text, "b");
        assert_eq!(tree[0].children[1].heading.text, "c");
        assert_eq!(tree[1].children[0].heading.text, "e");
    }
}
