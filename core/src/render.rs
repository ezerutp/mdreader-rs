//! Markdown a HTML.
//!
//! Produce solo el fragmento del cuerpo y los datos del documento (indice,
//! titulo, estadisticas). Vestirlo con tema, estilos y scripts es cosa de la
//! interfaz: asi el mismo cuerpo sirve para la vista, la vista previa del modo
//! edicion y la exportacion a PDF.
//!
//! Todo se resuelve en un solo recorrido de los eventos del parser: las anclas
//! se asignan mientras se emite el HTML, asi el `id` y el indice no pueden
//! divergir.

use std::path::Path;

use pulldown_cmark::{CodeBlockKind, CowStr, Event, Options, Parser, Tag, TagEnd};
use serde::Serialize;
use serde_json::{Map, Value};

use crate::highlight;
use crate::sanitize::sanitize_document;
use crate::toc::{build_tree, Heading, SlugAllocator, TocNode};

/// Palabras por minuto para estimar el tiempo de lectura de un texto tecnico.
const WORDS_PER_MINUTE: usize = 220;

/// Resultado de renderizar un documento.
#[derive(Debug, Clone, Default, Serialize)]
pub struct RenderResult {
    /// Cuerpo HTML ya saneado.
    pub html: String,
    pub headings: Vec<Heading>,
    pub toc: Vec<TocNode>,
    pub title: Option<String>,
    pub front_matter: Map<String, Value>,
    pub front_matter_raw: String,
    pub has_math: bool,
    pub has_mermaid: bool,
    pub remote_images: usize,
    pub words: usize,
    pub reading_minutes: usize,
}

/// Convierte un documento Markdown en HTML saneado mas sus metadatos.
pub fn render(markdown: &str) -> RenderResult {
    render_with(markdown, None)
}

/// Igual que `render`, con las imagenes relativas resueltas contra `base_dir`
/// (la carpeta del documento).
pub fn render_with(markdown: &str, base_dir: Option<&Path>) -> RenderResult {
    let mut state = State::default();
    let mut events: Vec<Event> = Vec::new();

    for event in Parser::new_ext(markdown, options()) {
        state.handle(event, &mut events);
    }
    state.flush_text(&mut events);

    let mut body = String::with_capacity(markdown.len() * 3 / 2);
    pulldown_cmark::html::push_html(&mut body, events.into_iter());

    let mut result = state.result;
    let front = front_matter_html(&result.front_matter, &result.front_matter_raw);
    let sanitized = sanitize_document(&(front + &body), base_dir);
    result.html = sanitized.html;
    result.remote_images = sanitized.remote_images;
    result.toc = build_tree(&result.headings);
    result.title = declared_title(&result.front_matter).or_else(|| {
        result
            .headings
            .iter()
            .find(|h| h.level == 1)
            .map(|h| h.text.clone())
    });
    result.reading_minutes = result.words.div_ceil(WORDS_PER_MINUTE);
    result
}

fn options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS
        | Options::ENABLE_MATH
        | Options::ENABLE_GFM
}

/// Estado del recorrido. Cada bloque que necesita ver su contenido completo
/// antes de emitir (encabezado, codigo, front matter) se acumula aparte.
#[derive(Default)]
struct State {
    result: RenderResult,
    slugs: SlugAllocator,
    /// Posicion del marcador de apertura del encabezado abierto, y su texto.
    heading: Option<(usize, u8, String)>,
    /// Lenguaje y texto del bloque de codigo abierto.
    code: Option<(String, String)>,
    in_front_matter: bool,
    link_depth: usize,
    /// Texto pendiente. El parser parte el texto en cada `_` o `*` que podria
    /// abrir un enfasis; se junta antes de buscar URLs, si no
    /// `https://x.com/a_b` se cortaria en el `_`.
    text: String,
}

impl State {
    fn handle<'a>(&mut self, event: Event<'a>, out: &mut Vec<Event<'a>>) {
        if let Event::Text(text) = &event {
            if !self.in_front_matter && self.code.is_none() {
                self.text.push_str(text);
                return;
            }
        }
        self.flush_text(out);

        if self.in_front_matter {
            match event {
                Event::Text(text) => self.result.front_matter_raw.push_str(&text),
                Event::End(TagEnd::MetadataBlock(_)) => {
                    self.in_front_matter = false;
                    self.result.front_matter = parse_front_matter(&self.result.front_matter_raw);
                }
                _ => {}
            }
            return;
        }

        if let Some((_, code)) = self.code.as_mut() {
            match event {
                Event::Text(text) => code.push_str(&text),
                Event::End(TagEnd::CodeBlock) => {
                    let (lang, code) = self.code.take().unwrap_or_default();
                    out.push(Event::Html(self.code_block(&lang, &code).into()));
                }
                _ => {}
            }
            return;
        }

        match event {
            Event::Start(Tag::MetadataBlock(_)) => self.in_front_matter = true,
            Event::Start(Tag::CodeBlock(kind)) => {
                let lang = match kind {
                    CodeBlockKind::Fenced(info) => info
                        .split_whitespace()
                        .next()
                        .unwrap_or("")
                        .to_ascii_lowercase(),
                    CodeBlockKind::Indented => String::new(),
                };
                self.code = Some((lang, String::new()));
            }
            Event::Start(Tag::Heading { level, .. }) => {
                // Marcador: se reemplaza al cerrar, cuando ya se conoce el texto.
                self.heading = Some((out.len(), level as u8, String::new()));
                out.push(Event::Html(CowStr::Borrowed("")));
            }
            Event::End(TagEnd::Heading(_)) => {
                if let Some((marker, level, text)) = self.heading.take() {
                    let text = text.trim().to_string();
                    let anchor = self.slugs.allocate(&text);
                    out[marker] = Event::Html(format!("<h{level} id=\"{anchor}\">").into());
                    out.push(Event::Html(format!("</h{level}>\n").into()));
                    self.result.headings.push(Heading {
                        level,
                        text,
                        anchor,
                    });
                }
            }
            Event::Start(Tag::Link { .. }) => {
                self.link_depth += 1;
                out.push(event);
            }
            Event::End(TagEnd::Link) => {
                self.link_depth = self.link_depth.saturating_sub(1);
                out.push(event);
            }
            Event::Code(code) => {
                self.count_words(&code);
                self.push_heading_text(&code);
                out.push(Event::Code(code));
            }
            Event::InlineMath(tex) => {
                self.result.has_math = true;
                out.push(Event::Html(math_html(&tex, "inline").into()));
            }
            Event::DisplayMath(tex) => {
                self.result.has_math = true;
                out.push(Event::Html(math_html(&tex, "block").into()));
            }
            other => out.push(other),
        }
    }

    fn flush_text<'a>(&mut self, out: &mut Vec<Event<'a>>) {
        if self.text.is_empty() {
            return;
        }
        let text = std::mem::take(&mut self.text);
        self.count_words(&text);
        self.push_heading_text(&text);
        match (self.link_depth == 0).then(|| linkify(&text)).flatten() {
            Some(html) => out.push(Event::Html(html.into())),
            None => out.push(Event::Text(text.into())),
        }
    }

    fn push_heading_text(&mut self, text: &str) {
        if let Some((_, _, heading_text)) = self.heading.as_mut() {
            heading_text.push_str(text);
        }
    }

    fn count_words(&mut self, text: &str) {
        self.result.words += text.split_whitespace().count();
    }

    fn code_block(&mut self, lang: &str, code: &str) -> String {
        let escaped = escape(code);
        if lang == "mermaid" {
            // Mermaid lee el texto del <pre> y lo reemplaza por un SVG en la interfaz.
            self.result.has_mermaid = true;
            return format!("<pre class=\"mermaid\">{escaped}</pre>\n");
        }
        let body = if lang.is_empty() {
            None
        } else {
            highlight::highlight(code, lang)
        }
        .unwrap_or(escaped);
        format!(
            "<div class=\"code-block\" data-lang=\"{}\"><pre><code>{body}</code></pre></div>\n",
            escape(lang)
        )
    }
}

fn math_html(tex: &str, kind: &str) -> String {
    // El TeX va escapado: hasta que KaTeX corre es texto plano.
    format!("<span class=\"math {kind}\">{}</span>", escape(tex))
}

fn escape(text: &str) -> String {
    html_escape::encode_text(text).into_owned()
}

/// Convierte en links las URLs sueltas del texto. Devuelve `None` si no hay
/// ninguna, para no tocar el evento.
fn linkify(text: &str) -> Option<String> {
    let mut html = String::new();
    let mut rest = text;
    let mut found = false;

    while let Some(start) = find_url_start(rest) {
        let tail = &rest[start..];
        let end = url_end(tail);
        if end == 0 {
            html.push_str(&escape(&rest[..start + 1]));
            rest = &rest[start + 1..];
            continue;
        }
        found = true;
        let url = &tail[..end];
        let href = if url.starts_with("www.") {
            format!("https://{url}")
        } else {
            url.to_string()
        };
        html.push_str(&escape(&rest[..start]));
        html.push_str(&format!(
            "<a href=\"{}\">{}</a>",
            html_escape::encode_double_quoted_attribute(&href),
            escape(url)
        ));
        rest = &tail[end..];
    }

    found.then(|| {
        html.push_str(&escape(rest));
        html
    })
}

fn find_url_start(text: &str) -> Option<usize> {
    ["https://", "http://", "www."]
        .iter()
        .filter_map(|prefix| {
            text.match_indices(prefix)
                .find(|(i, _)| *i == 0 || !text[..*i].ends_with(|c: char| c.is_alphanumeric()))
                .map(|(i, _)| i)
        })
        .min()
}

/// Largo de la URL al principio de `text`, sin la puntuacion final que casi
/// siempre es del texto ("ver https://x.com.") ni un parentesis sin abrir.
fn url_end(text: &str) -> usize {
    let mut end = text
        .find(|c: char| c.is_whitespace() || c == '<' || c == '>' || c == '"')
        .unwrap_or(text.len());
    loop {
        let url = &text[..end];
        let Some(last) = url.chars().last() else {
            return 0;
        };
        let unbalanced = last == ')' && url.matches('(').count() < url.matches(')').count();
        if ".,:;!?'*_".contains(last) || unbalanced {
            end -= last.len_utf8();
        } else {
            break;
        }
    }
    let scheme_only = ["https://", "http://", "www."]
        .iter()
        .any(|p| text[..end] == **p);
    if scheme_only {
        0
    } else {
        end
    }
}

/// Parsea el YAML del front matter. Nunca falla: un bloque malformado queda
/// vacio y se muestra crudo, en vez de tirar abajo el documento.
fn parse_front_matter(raw: &str) -> Map<String, Value> {
    let Ok(yaml) = serde_yaml_ng::from_str::<serde_yaml_ng::Value>(raw) else {
        return Map::new();
    };
    let serde_yaml_ng::Value::Mapping(mapping) = yaml else {
        return Map::new();
    };
    mapping
        .into_iter()
        .filter_map(|(key, value)| {
            let key = match key {
                serde_yaml_ng::Value::String(s) => s,
                other => serde_yaml_ng::to_string(&other).ok()?.trim().to_string(),
            };
            Some((key, serde_json::to_value(value).unwrap_or(Value::Null)))
        })
        .collect()
}

fn declared_title(front_matter: &Map<String, Value>) -> Option<String> {
    front_matter
        .get("title")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_string)
}

/// Ficha con el front matter arriba del documento.
fn front_matter_html(data: &Map<String, Value>, raw: &str) -> String {
    if raw.trim().is_empty() {
        return String::new();
    }
    if data.is_empty() {
        return format!(
            "<div class=\"front-matter\"><pre>{}</pre></div>\n",
            escape(raw.trim())
        );
    }
    let rows: String = data
        .iter()
        .map(|(key, value)| {
            format!(
                "<dt>{}</dt><dd>{}</dd>",
                escape(key),
                escape(&format_value(value))
            )
        })
        .collect();
    format!("<div class=\"front-matter\"><dl>{rows}</dl></div>\n")
}

fn format_value(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::Bool(true) => "sí".into(),
        Value::Bool(false) => "no".into(),
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Array(items) => items
            .iter()
            .map(format_value)
            .collect::<Vec<_>>()
            .join(", "),
        Value::Object(map) => map
            .iter()
            .map(|(k, v)| format!("{k}: {}", format_value(v)))
            .collect::<Vec<_>>()
            .join(", "),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn html(md: &str) -> String {
        render(md).html
    }

    #[test]
    fn tabla_gfm() {
        let out = html("| a | b |\n|---|---|\n| 1 | 2 |");
        assert!(out.contains("<table>"), "{out}");
        assert!(out.contains("<th>a</th>"), "{out}");
    }

    #[test]
    fn alineacion_de_columna() {
        assert!(html("| a |\n|--:|\n| 1 |").contains("text-align:right"));
    }

    #[test]
    fn tachado_y_tareas() {
        assert!(html("~~x~~").contains("<del>x</del>"));
        let out = html("- [x] hecho\n- [ ] pendiente");
        assert!(out.contains("type=\"checkbox\""), "{out}");
        assert!(out.contains("checked"), "{out}");
    }

    #[test]
    fn nota_al_pie() {
        let out = html("texto[^1]\n\n[^1]: la nota");
        assert!(out.contains("footnote-reference"), "{out}");
        assert!(out.contains("la nota"), "{out}");
    }

    #[test]
    fn codigo_coloreado() {
        let out = html("```python\nx = 1\n```");
        assert!(out.contains("data-lang=\"python\""), "{out}");
        assert!(out.contains("class=\"hl-"), "{out}");
    }

    #[test]
    fn codigo_sin_lenguaje_no_se_adivina() {
        let out = html("```\nx = 1\n```");
        assert!(out.contains("data-lang=\"\""), "{out}");
        assert!(!out.contains("hl-"), "{out}");
    }

    #[test]
    fn lenguaje_desconocido_no_revienta() {
        assert!(html("```noexiste\nfoo\n```").contains("foo"));
    }

    #[test]
    fn codigo_se_escapa() {
        let out = html("```\n<script>alert(1)</script>\n```");
        assert!(out.contains("&lt;script&gt;"), "{out}");
    }

    #[test]
    fn mermaid_no_se_colorea() {
        let result = render("```mermaid\ngraph TD\n  A-->B\n```");
        assert!(result.has_mermaid);
        assert!(
            result.html.contains("<pre class=\"mermaid\">"),
            "{}",
            result.html
        );
        assert!(!result.html.contains("hl-"));
    }

    #[test]
    fn math_inline_y_bloque() {
        let result = render("Inline $x^2$ y\n\n$$\n\\int x\n$$");
        assert!(result.has_math);
        assert!(
            result.html.contains("class=\"math inline\""),
            "{}",
            result.html
        );
        assert!(
            result.html.contains("class=\"math block\""),
            "{}",
            result.html
        );
    }

    #[test]
    fn math_se_escapa() {
        let out = html("$a < b <b>x</b>$");
        assert!(out.contains("&lt;"), "{out}");
        assert!(!out.contains("<b>"), "{out}");
    }

    #[test]
    fn front_matter() {
        let result = render("---\ntitle: Hola\ntags: [a, b]\nborrador: true\n---\n\n# Otro");
        assert_eq!(
            result.front_matter.get("title").and_then(Value::as_str),
            Some("Hola")
        );
        assert_eq!(result.title.as_deref(), Some("Hola"));
        assert!(result.html.contains("<dd>a, b</dd>"), "{}", result.html);
        assert!(result.html.contains("<dd>sí</dd>"), "{}", result.html);
    }

    #[test]
    fn front_matter_roto_no_tira_el_documento() {
        let result = render("---\ntitle: [sin cerrar\n---\n\n# Titulo");
        assert!(result.front_matter.is_empty());
        assert!(result.html.contains("Titulo"));
        assert!(
            result.html.contains("<pre>title: [sin cerrar</pre>"),
            "{}",
            result.html
        );
    }

    #[test]
    fn titulo_cae_al_primer_h1() {
        assert_eq!(
            render("## Antes\n\n# Primero\n\n# Segundo")
                .title
                .as_deref(),
            Some("Primero")
        );
    }

    #[test]
    fn anclas_en_el_html_y_en_el_indice() {
        let result = render("## Instalación");
        assert_eq!(result.headings[0].anchor, "instalacion");
        assert!(
            result.html.contains("id=\"instalacion\""),
            "{}",
            result.html
        );
    }

    #[test]
    fn duplicados_reciben_sufijo() {
        let result = render("# Notas\n## Notas\n## Notas");
        let anchors: Vec<_> = result.headings.iter().map(|h| h.anchor.as_str()).collect();
        assert_eq!(anchors, ["notas", "notas-1", "notas-2"]);
    }

    #[test]
    fn texto_del_indice_sin_marcas() {
        let result = render("## Instalar **rapido** con `pip`");
        assert_eq!(result.headings[0].text, "Instalar rapido con pip");
        assert!(
            result.html.contains("<strong>rapido</strong>"),
            "{}",
            result.html
        );
    }

    #[test]
    fn indice_anidado() {
        let result = render("# A\n## B\n### C\n## D");
        assert_eq!(result.toc.len(), 1);
        assert_eq!(result.toc[0].children.len(), 2);
        assert_eq!(result.toc[0].children[0].children[0].heading.text, "C");
    }

    #[test]
    fn html_crudo_con_imagen_remota_tambien_cuenta() {
        let result = render("<p align=\"center\"><img src=\"https://img.shields.io/x.svg\"></p>");
        assert_eq!(result.remote_images, 1);
        assert!(result.html.contains("mdremote:"), "{}", result.html);
    }

    #[test]
    fn cuenta_imagenes_remotas() {
        let result = render("![a](https://x/a.png) ![b](http://x/b.png) ![c](local.png)");
        assert_eq!(result.remote_images, 2);
        assert_eq!(render("![a](//cdn/x.png)").remote_images, 1);
        assert_eq!(render("![a](data:image/png;base64,AA)").remote_images, 0);
    }

    #[test]
    fn urls_sueltas_se_vuelven_links() {
        let out = html("ver https://example.com/a_(b). y www.rust-lang.org");
        assert!(
            out.contains("<a href=\"https://example.com/a_(b)\">"),
            "{out}"
        );
        assert!(out.contains("</a>. y"), "{out}");
        assert!(
            out.contains("<a href=\"https://www.rust-lang.org\">www.rust-lang.org</a>"),
            "{out}"
        );
    }

    #[test]
    fn url_dentro_de_un_link_no_se_duplica() {
        let out = html("[https://a.com](https://a.com)");
        assert_eq!(out.matches("<a ").count(), 1, "{out}");
    }

    #[test]
    fn html_crudo_pasa_saneado() {
        let out = html("<p align=\"center\">hola</p>\n\n<script>alert(1)</script>");
        assert!(out.contains("align=\"center\""), "{out}");
        assert!(!out.contains("alert"), "{out}");
    }

    #[test]
    fn details_partido_en_varios_bloques() {
        let out = html("<details>\n<summary>Mas</summary>\n\nContenido **fuerte**\n\n</details>");
        assert!(out.contains("<details>"), "{out}");
        assert!(out.contains("<strong>fuerte</strong>"), "{out}");
    }

    #[test]
    fn palabras_y_minutos() {
        let result = render(&"palabra ".repeat(440));
        assert_eq!(result.words, 440);
        assert_eq!(result.reading_minutes, 2);
        assert_eq!(render("").reading_minutes, 0);
    }

    #[test]
    fn documento_completo() {
        let md = include_str!("../tests/fixtures/completo.md");
        let result = render(md);
        assert!(result.has_math && result.has_mermaid);
        assert!(
            !result.html.contains("<script"),
            "el fixture trae un script que debe quedar neutralizado"
        );
        assert!(result.headings.len() > 5);
        assert!(result.remote_images >= 1);
    }
}
