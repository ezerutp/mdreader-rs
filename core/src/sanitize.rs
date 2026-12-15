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

use std::collections::{HashMap, HashSet};

use ammonia::Builder;
use once_cell::sync::Lazy;

/// Etiquetas que aportan al documento y no ejecutan nada.
const TAGS: &[&str] = &[
    "a", "abbr", "b", "blockquote", "br", "caption", "cite", "code", "col", "colgroup", "dd",
    "del", "details", "div", "dl", "dt", "em", "figcaption", "figure", "h1", "h2", "h3", "h4",
    "h5", "h6", "hr", "i", "img", "input", "ins", "kbd", "li", "mark", "ol", "p", "picture",
    "pre", "q", "s", "samp", "section", "small", "source", "span", "strong", "sub", "summary",
    "sup", "table", "tbody", "td", "tfoot", "th", "thead", "tr", "u", "ul", "var",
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
    "text-align", "vertical-align", "width", "height", "max-width", "min-width", "color",
    "background-color", "font-weight", "font-style", "font-size", "text-decoration",
    "margin", "margin-top", "margin-right", "margin-bottom", "margin-left", "padding",
    "padding-top", "padding-right", "padding-bottom", "padding-left", "border", "border-radius",
    "float", "white-space",
];

static SANITIZER: Lazy<Builder<'static>> = Lazy::new(|| {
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
        .url_schemes(["http", "https", "mailto", "tel", "file", "data"].into_iter().collect())
        .link_rel(None)
        .strip_comments(true)
        .attribute_filter(filter_attribute);
    builder
});

/// Limpia un fragmento HTML con la lista blanca.
pub fn sanitize(html: &str) -> String {
    SANITIZER.clean(html).to_string()
}

fn filter_attribute<'a>(
    element: &str,
    attribute: &str,
    value: &'a str,
) -> Option<std::borrow::Cow<'a, str>> {
    match attribute {
        // `data:` solo como imagen: `data:text/html` ejecuta HTML con el origen
        // de la pagina.
        "src" | "href" | "srcset" if is_data_url(value) => {
            (element != "a" && value.trim_start()[5..].to_ascii_lowercase().starts_with("image/"))
                .then(|| value.into())
        }
        "style" => clean_style(value).map(Into::into),
        // Una casilla de tarea es lo unico que el documento puede poner como input.
        "type" if element == "input" => Some("checkbox".into()),
        _ => Some(value.into()),
    }
}

fn is_data_url(value: &str) -> bool {
    value.trim_start().get(..5).is_some_and(|s| s.eq_ignore_ascii_case("data:"))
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
    use super::sanitize;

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
