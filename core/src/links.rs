//! A donde lleva un link del documento.
//!
//! Un `.md` relativo se abre adentro del lector, con historial; la web va al
//! navegador; `#ancla` hace scroll. Cualquier otro esquema (`javascript:`,
//! `ftp:`, uno inventado) no hace nada: el saneo ya deberia haberlo quitado,
//! pero la interfaz no depende de eso.

use std::path::{Component, Path, PathBuf};

use serde::Serialize;

use crate::images::{file_url_path, percent_decode};

const MARKDOWN_EXTS: &[&str] = &["md", "markdown", "mdown", "mkd", "mkdn"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum LinkTarget {
    /// Ancla dentro del mismo documento.
    Anchor { fragment: String },
    /// Pagina web o correo: se abre con la aplicacion del sistema.
    External { url: String },
    /// Otro documento Markdown, que se abre en el lector.
    Markdown {
        path: PathBuf,
        fragment: Option<String>,
    },
    /// Un archivo o carpeta que no es Markdown.
    File { path: PathBuf },
    /// Una ruta local que no existe.
    Missing { path: PathBuf },
    /// Un esquema que no se abre.
    Blocked,
}

pub fn is_markdown(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| MARKDOWN_EXTS.contains(&e.to_ascii_lowercase().as_str()))
}

/// Resuelve `href` visto desde el documento `doc`.
pub fn resolve(doc: &Path, href: &str) -> LinkTarget {
    let href = href.trim();
    if let Some(fragment) = href.strip_prefix('#') {
        return LinkTarget::Anchor {
            fragment: percent_decode(fragment),
        };
    }

    let local = match scheme(href).as_deref() {
        Some("http" | "https" | "mailto") => {
            return LinkTarget::External {
                url: href.to_string(),
            }
        }
        Some("file") => file_url_path(&href[5..]),
        Some(_) => return LinkTarget::Blocked,
        None if href.starts_with("//") => {
            return LinkTarget::External {
                url: format!("https:{href}"),
            }
        }
        None => href.to_string(),
    };

    let (path_part, fragment) = match local.split_once('#') {
        Some((path, fragment)) => (path, Some(percent_decode(fragment))),
        None => (local.as_str(), None),
    };
    let path_part = path_part.split('?').next().unwrap_or("");
    if path_part.is_empty() {
        return match fragment {
            Some(fragment) => LinkTarget::Anchor { fragment },
            None => LinkTarget::Markdown {
                path: doc.to_path_buf(),
                fragment: None,
            },
        };
    }

    let decoded = percent_decode(path_part);
    let candidate = Path::new(&decoded);
    let base = doc.parent().unwrap_or(Path::new("/"));
    let path = normalize(&if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        base.join(candidate)
    });

    if path.is_dir() {
        // Una carpeta con README se lee como su documento principal, igual que en GitHub.
        if let Some(readme) = find_readme(&path) {
            return LinkTarget::Markdown {
                path: readme,
                fragment,
            };
        }
        return LinkTarget::File { path };
    }
    if !path.exists() {
        return LinkTarget::Missing { path };
    }
    if is_markdown(&path) {
        LinkTarget::Markdown { path, fragment }
    } else {
        LinkTarget::File { path }
    }
}

fn scheme(url: &str) -> Option<String> {
    let (scheme, _) = url.split_once(':')?;
    let valid = scheme.len() > 1
        && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c));
    valid.then(|| scheme.to_ascii_lowercase())
}

fn find_readme(dir: &Path) -> Option<PathBuf> {
    ["README.md", "readme.md", "Readme.md", "index.md"]
        .iter()
        .map(|name| dir.join(name))
        .find(|p| p.is_file())
}

/// Quita `.` y `..` sin tocar el disco: con `canonicalize` un link a un
/// archivo que no existe no se podria reportar con su ruta.
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn fixture() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mdreader-links-{}", std::process::id()));
        fs::create_dir_all(dir.join("docs/guia")).unwrap();
        fs::write(dir.join("README.md"), "# r").unwrap();
        fs::write(dir.join("docs/instalar.md"), "# i").unwrap();
        fs::write(dir.join("docs/guia/README.md"), "# g").unwrap();
        fs::write(dir.join("docs/plano.pdf"), "").unwrap();
        dir
    }

    #[test]
    fn todos_los_casos() {
        let dir = fixture();
        let doc = dir.join("README.md");

        assert_eq!(
            resolve(&doc, "#instalaci%C3%B3n"),
            LinkTarget::Anchor {
                fragment: "instalación".into()
            }
        );
        assert_eq!(
            resolve(&doc, "https://example.com"),
            LinkTarget::External {
                url: "https://example.com".into()
            }
        );
        assert_eq!(resolve(&doc, "javascript:alert(1)"), LinkTarget::Blocked);
        assert_eq!(
            resolve(&doc, "docs/instalar.md#paso-2"),
            LinkTarget::Markdown {
                path: dir.join("docs/instalar.md"),
                fragment: Some("paso-2".into())
            }
        );
        assert_eq!(
            resolve(&dir.join("docs/instalar.md"), "../README.md"),
            LinkTarget::Markdown {
                path: doc.clone(),
                fragment: None
            }
        );
        assert_eq!(
            resolve(&doc, "docs/guia/"),
            LinkTarget::Markdown {
                path: dir.join("docs/guia/README.md"),
                fragment: None
            }
        );
        assert_eq!(
            resolve(&doc, "docs/plano.pdf"),
            LinkTarget::File {
                path: dir.join("docs/plano.pdf")
            }
        );
        assert_eq!(
            resolve(&doc, "no-existe.md"),
            LinkTarget::Missing {
                path: dir.join("no-existe.md")
            }
        );

        fs::remove_dir_all(dir).ok();
    }
}
