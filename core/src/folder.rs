//! Los documentos de la carpeta, para la seccion "En esta carpeta" del panel.
//!
//! Solo entran archivos Markdown y las subcarpetas que tienen alguno adentro.
//! Hay un tope de profundidad y de entradas: abrir un `.md` suelto en `~` no
//! puede ponerse a recorrer todo el disco.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::links::is_markdown;

const MAX_DEPTH: usize = 3;
const MAX_ENTRIES: usize = 400;
const SKIP_DIRS: &[&str] = &[
    "node_modules",
    "target",
    "venv",
    "__pycache__",
    "build",
    "dist",
];

#[derive(Debug, Clone, Serialize)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Entry>,
}

/// Arbol de documentos bajo `dir`.
pub fn list(dir: &Path) -> Vec<Entry> {
    let mut budget = MAX_ENTRIES;
    walk(dir, 0, &mut budget)
}

fn walk(dir: &Path, depth: usize, budget: &mut usize) -> Vec<Entry> {
    let Ok(read) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut items: Vec<(String, PathBuf, bool)> = read
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                return None;
            }
            // `metadata` sigue enlaces: un enlace a una carpeta cuenta como carpeta.
            let is_dir = entry.path().metadata().ok()?.is_dir();
            Some((name, entry.path(), is_dir))
        })
        .collect();
    items.sort_by_key(|item| order_key(&item.0));

    let mut out = Vec::new();
    for (name, path, is_dir) in items {
        if *budget == 0 {
            break;
        }
        if is_dir {
            if depth + 1 >= MAX_DEPTH || SKIP_DIRS.contains(&name.as_str()) {
                continue;
            }
            let children = walk(&path, depth + 1, budget);
            if !children.is_empty() {
                *budget = budget.saturating_sub(1);
                out.push(Entry {
                    name,
                    path,
                    is_dir,
                    children,
                });
            }
        } else if is_markdown(&path) {
            *budget -= 1;
            out.push(Entry {
                name,
                path,
                is_dir,
                children: Vec::new(),
            });
        }
    }
    out
}

/// README primero, despues alfabetico sin distinguir mayusculas.
fn order_key(name: &str) -> (bool, String) {
    let lower = name.to_lowercase();
    (!lower.starts_with("readme."), lower)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solo_markdown_y_carpetas_con_markdown() {
        let dir = std::env::temp_dir().join(format!("mdreader-folder-{}", std::process::id()));
        for sub in ["docs", "vacia", "node_modules/pkg", ".git"] {
            fs::create_dir_all(dir.join(sub)).unwrap();
        }
        for file in [
            "notas.md",
            "README.md",
            "CHANGELOG.md",
            "foto.png",
            "docs/a.md",
            "node_modules/pkg/x.md",
            ".git/y.md",
        ] {
            fs::write(dir.join(file), "").unwrap();
        }

        let names: Vec<_> = list(&dir).iter().map(|e| e.name.clone()).collect();
        assert_eq!(names, ["README.md", "CHANGELOG.md", "docs", "notas.md"]);
        let docs = list(&dir).into_iter().find(|e| e.is_dir).unwrap();
        assert_eq!(docs.children[0].name, "a.md");

        fs::remove_dir_all(dir).ok();
    }
}
