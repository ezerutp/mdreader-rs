//! Saneo del HTML que se le entrega al motor web.
//!
//! El parser deja pasar el HTML crudo del documento porque sin eso los READMEs
//! reales se ven rotos (`<p align="center">`, `<details>`, badges). Pero un `.md`
//! abierto con doble clic puede venir de cualquier lado y se dibuja en un motor
//! con JavaScript activo, que KaTeX y Mermaid necesitan.
//!
//! El filtro es por lista blanca y corre sobre el HTML completo ya renderizado,
//! no sobre trozos: lo que no esta permitido se descarta. Una lista negra
//! envejece mal porque depende de haber enumerado todos los vectores.
//!
//! Diferencia con la version Python: una etiqueta desconocida (`<svg>`) se
//! descarta conservando su texto, en vez de mostrarse escapada. Es lo que hace
//! ammonia, que parsea con html5ever igual que un navegador.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use ammonia::Builder;

use crate::images;

/// Etiquetas que aportan al documento y no ejecutan nada.
const TAGS: &[&str] = &[
    "a",
    "abbr",
    "b",
    "blockquote",
    "br",
    "caption",
    "cite",
    "code",
    "col",
    "colgroup",
    "dd",
    "del",
    "details",
    "div",
    "dl",
    "dt",
    "em",
    "figcaption",
    "figure",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "hr",
    "i",
    "img",
    "input",
    "ins",
    "kbd",
    "li",
    "mark",
    "ol",
    "p",
    "picture",
    "pre",
    "q",
    "s",
    "samp",
    "section",
    "small",
    "source",
    "span",
    "strong",
    "sub",
    "summary",
    "sup",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "tr",
    "u",
    "ul",
    "var",
];

/// Etiquetas que se descartan junto con su contenido. Sin esto, quitar solo
/// el `<script>` dejaria su codigo visible como texto.
const DROP_WITH_CONTENT: &[&str] = &[
    "script", "style", "iframe", "object", "embed", "template", "noscript", "textarea", "select",
];

const GENERIC_ATTRS: &[&str] = &["id", "class", "title", "align", "dir", "lang", "style"];

const TAG_ATTRS: &[(&str, &[&str])] = &[
    ("a", &["href", "name", "target"]),
    ("img", &["src", "alt", "width", "height", "loading"]),
    ("source", &["srcset", "type", "media"]),
    ("td", &["colspan", "rowspan", "valign"]),
    ("th", &["colspan", "rowspan", "valign", "scope"]),
    ("col", &["span", "width"]),
    ("colgroup", &["span"]),
    ("ol", &["start", "type", "reversed"]),
    ("details", &["open"]),
    ("del", &["datetime"]),
    ("ins", &["datetime"]),
    // Las casillas de las listas de tareas.
    ("input", &["type", "checked", "disabled"]),
    // La etiqueta de lenguaje de los bloques de codigo.
    ("div", &["data-lang"]),
];

/// Propiedades de `style` que se conservan. Es una lista blanca a proposito:
/// `position: fixed` o `z-index` dejarian a un documento tapar la interfaz.
const STYLE_PROPS: &[&str] = &[
    "text-align",
    "vertical-align",
    "width",
    "height",
    "max-width",
    "min-width",
    "color",
    "background-color",
    "font-weight",
    "font-style",
    "font-size",
    "text-decoration",
    "margin",
    "margin-top",
    "margin-right",
    "margin-bottom",
    "margin-left",
    "padding",
    "padding-top",
    "padding-right",
    "padding-bottom",
    "padding-left",
    "border",
    "border-radius",
    "float",
    "white-space",
];

/// Resultado de sanear un documento.
pub struct Sanitized {
    pub html: String,
    /// Imagenes que saldrian a la red, ya bloqueadas en el HTML.
    pub remote_images: usize,
}

/// Limpia un fragmento HTML con la lista blanca.
pub fn sanitize(html: &str) -> String {
    sanitize_document(html, None).html
}

/// Limpia el HTML de un documento y reescribe sus imagenes: las relativas se
/// resuelven contra `base_dir` y se sirven por el protocolo propio; las
/// remotas quedan bloqueadas (ver `images`).
pub fn sanitize_document(html: &str, base_dir: Option<&Path>) -> Sanitized {
    // ammonia pide un filtro 'static: la carpeta y el contador van por valor.
    let remote = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&remote);
    let base_dir: Option<PathBuf> = base_dir.map(Path::to_path_buf);
    let html = builder(move |element, attribute, value| {
        filter_attribute(element, attribute, value, base_dir.as_deref(), &counter)
    })
    .clean(html)
    .to_string();
    Sanitized {
        html,
        remote_images: remote.load(Ordering::Relaxed),
    }
}

/// El builder se arma en cada llamada porque el filtro depende del documento.
/// Cuesta unos microsegundos, nada al lado del parseo.
fn builder<F>(filter: F) -> Builder<'static>
where
    F: for<'u> Fn(&str, &str, &'u str) -> Option<Cow<'u, str>> + Send + Sync + 'static,
{
    let tag_attrs: HashMap<&str, HashSet<&str>> = TAG_ATTRS
        .iter()
        .map(|(tag, attrs)| (*tag, attrs.iter().copied().collect()))
        .collect();

    let mut builder = Builder::default();
    builder
        .tags(TAGS.iter().copied().collect())
        .clean_content_tags(DROP_WITH_CONTENT.iter().copied().collect())
        .generic_attributes(GENERIC_ATTRS.iter().copied().collect())
        .tag_attributes(tag_attrs)
        .url_schemes(
            ["http", "https", "mailto", "tel", "file", "data"]
                .into_iter()
                .collect(),
        )
        .link_rel(None)
        .strip_comments(true)
        .attribute_filter(filter);
    builder
}

/// Corre despues de que ammonia valido los esquemas de las URLs, asi que lo
/// que se reescribe aca ya paso la lista blanca.
fn filter_attribute<'v>(
    element: &str,
    attribute: &str,
    value: &'v str,
    base_dir: Option<&Path>,
    remote: &AtomicUsize,
) -> Option<Cow<'v, str>> {
    match attribute {
        // `data:` solo como imagen: `data:text/html` ejecuta HTML con el origen
        // de la pagina.
        "src" | "href" | "srcset" if is_data_url(value) => (element != "a"
            && value.trim_start()[5..]
                .to_ascii_lowercase()
                .starts_with("image/"))
        .then(|| value.into()),
        "src" if element == "img" => Some(rewrite_image(value, base_dir, remote)),
        "srcset" => Some(
            value
                .split(',')
                .map(|candidate| {
                    let candidate = candidate.trim();
                    let (url, descriptor) = candidate.split_once(' ').unwrap_or((candidate, ""));
                    format!("{} {descriptor}", rewrite_image(url, base_dir, remote))
                        .trim()
                        .to_string()
                })
                .collect::<Vec<_>>()
                .join(", ")
                .into(),
        ),
        "style" => clean_style(value).map(Into::into),
        // Una casilla de tarea es lo unico que el documento puede poner como input.
        "type" if element == "input" => Some("checkbox".into()),
        _ => Some(value.into()),
    }
}

fn rewrite_image<'v>(src: &'v str, base_dir: Option<&Path>, remote: &AtomicUsize) -> Cow<'v, str> {
    if images::is_remote(src) {
        remote.fetch_add(1, Ordering::Relaxed);
    }
    images::rewrite_src(src, base_dir).map_or(Cow::Borrowed(src), Cow::Owned)
}

fn is_data_url(value: &str) -> bool {
    value
        .trim_start()
        .get(..5)
        .is_some_and(|s| s.eq_ignore_ascii_case("data:"))
}

/// Conserva solo las declaraciones de propiedades permitidas y sin `url()`,
/// `expression()` ni esquemas ejecutables.
fn clean_style(value: &str) -> Option<String> {
    let kept: Vec<String> = value
        .split(';')
        .filter_map(|decl| {
            let (name, val) = decl.split_once(':')?;
            let name = name.trim().to_ascii_lowercase();
            let val = val.trim();
            let squashed: String = val.to_ascii_lowercase().split_whitespace().collect();
            let dangerous = ["url(", "expression(", "javascript:", "@import", "behavior"]
                .iter()
                .any(|bad| squashed.contains(bad));
            (STYLE_PROPS.contains(&name.as_str()) && !dangerous && !val.is_empty())
                .then(|| format!("{name}:{val}"))
        })
        .collect();
    (!kept.is_empty()).then(|| kept.join(";"))
}

#[cfg(test)]
mod tests {
    use super::{sanitize, sanitize_document};
    use std::path::Path;

    #[test]
    fn imagenes_remotas_bloqueadas_y_contadas() {
        let out = sanitize_document(
            "<img src=\"https://t.co/p.gif\"><picture><source srcset=\"https://x/a.png 2x, b.png\"></picture>",
            Some(Path::new("/doc")),
        );
        assert_eq!(out.remote_images, 2);
        assert!(!out.html.contains("src=\"https:"), "{}", out.html);
        assert!(
            out.html.contains("mdremote:https://t.co/p.gif"),
            "{}",
            out.html
        );
        assert!(
            out.html
                .contains("mdremote:https://x/a.png 2x, mdimg://localhost/doc/b.png"),
            "{}",
            out.html
        );
    }

    #[test]
    fn imagen_local_por_el_protocolo_propio() {
        let out = sanitize_document(
            "<p align=\"center\"><img src=\"logo.png\"></p>",
            Some(Path::new("/r")),
        );
        assert!(
            out.html.contains("src=\"mdimg://localhost/r/logo.png\""),
            "{}",
            out.html
        );
    }

    #[test]
    fn links_no_se_tocan() {
        let out = sanitize_document("<a href=\"otro.md\">x</a>", Some(Path::new("/r")));
        assert!(out.html.contains("href=\"otro.md\""), "{}", out.html);
    }

    #[test]
    fn script_se_descarta_con_su_contenido() {
        let out = sanitize("antes<script>alert(1)</script>despues");
        assert!(!out.contains("alert"));
        assert!(out.contains("despues"));
    }

    #[test]
    fn style_se_descarta_con_su_contenido() {
        let out = sanitize("<style>body{display:none}</style>hola");
        assert!(!out.contains("display"));
        assert!(out.contains("hola"));
    }

    #[test]
    fn iframe_object_embed() {
        for tag in ["iframe", "object", "embed"] {
            let out = sanitize(&format!("<{tag} src='https://x'>contenido</{tag}>"));
            assert!(!out.contains(tag), "{tag}: {out}");
        }
    }

    #[test]
    fn atributos_on_se_eliminan() {
        for html in [
            "<img src='a.png' onerror='alert(1)'>",
            "<img src='a.png' ONERROR='alert(1)'>",
            "<img src='a.png' onload=alert(1)>",
        ] {
            let out = sanitize(html);
            assert!(!out.contains("alert"), "{out}");
            assert!(out.contains("a.png"), "{out}");
        }
    }

    #[test]
    fn href_javascript() {
        let out = sanitize("<a href='javascript:alert(1)'>x</a>");
        assert!(!out.contains("javascript"));
        assert_eq!(out, "<a>x</a>");
    }

    #[test]
    fn javascript_partido_por_salto_de_linea() {
        let out = sanitize("<a href='java\nscript:alert(1)'>x</a>");
        assert!(!out.contains("alert"), "{out}");
    }

    #[test]
    fn data_text_html_bloqueado_data_image_permitido() {
        assert!(!sanitize("<img src='data:text/html,<b>x'>").contains("data:"));
        assert!(sanitize("<img src='data:image/png;base64,AA'>").contains("data:image/png"));
        assert!(!sanitize("<a href='data:image/png;base64,AA'>x</a>").contains("data:"));
    }

    #[test]
    fn style_con_expression() {
        let out = sanitize("<div style='width: expression(alert(1))'>x</div>");
        assert!(!out.contains("expression"));
        assert_eq!(out, "<div>x</div>");
    }

    #[test]
    fn style_que_podria_tapar_la_interfaz() {
        let out = sanitize("<div style='position:fixed;inset:0;z-index:9;color:red'>x</div>");
        assert!(!out.contains("position"), "{out}");
        assert!(!out.contains("z-index"), "{out}");
        assert!(out.contains("color:red"), "{out}");
    }

    #[test]
    fn style_con_url() {
        let out = sanitize("<p style=\"background-color: u r l(x); color: blue\">x</p>");
        assert!(out.contains("color:blue"), "{out}");
        let out = sanitize("<p style=\"background-color:url(https://t/p.png)\">x</p>");
        assert_eq!(out, "<p>x</p>");
    }

    #[test]
    fn comentario_con_markup_adentro() {
        let out = sanitize("a<!-- <script>alert(1)</script> -->b");
        assert!(!out.contains("alert"));
    }

    #[test]
    fn etiqueta_desconocida_se_descarta_conservando_el_texto() {
        let out = sanitize("<svg><circle/>texto</svg>");
        assert!(!out.contains("<svg"), "{out}");
        assert!(out.contains("texto"), "{out}");
    }

    #[test]
    fn details_y_summary() {
        let out = sanitize("<details><summary>mas</summary>contenido</details>");
        assert!(out.contains("<details>"));
        assert!(out.contains("<summary>"));
    }

    #[test]
    fn align_y_width_de_los_readme() {
        let out = sanitize("<p align=\"center\"><img src=\"logo.png\" width=\"200\"></p>");
        assert!(out.contains("align=\"center\""));
        assert!(out.contains("width=\"200\""));
    }

    #[test]
    fn style_inocuo_sobrevive() {
        let out = sanitize("<table><tr><td style=\"text-align: center\">x</td></tr></table>");
        assert!(out.contains("text-align:center"), "{out}");
    }

    #[test]
    fn input_solo_como_casilla() {
        let out = sanitize("<input type=\"password\" name=\"x\" checked>");
        assert!(out.contains("type=\"checkbox\""), "{out}");
        assert!(!out.contains("name"), "{out}");
        assert!(!sanitize("<textarea>hola</textarea>").contains("hola"));
    }

    #[test]
    fn entidades_se_conservan() {
        assert!(sanitize("a&nbsp;b").contains("&nbsp;"));
    }

    #[test]
    fn texto_plano_pasa_escapado() {
        assert_eq!(sanitize("a < b"), "a &lt; b");
    }
}
