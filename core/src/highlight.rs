//! Colores de los bloques de codigo.
//!
//! El HTML sale con clases (`hl-...`) y no con colores en linea: asi cambiar de
//! tema es cambiar un atributo en `<html>`, sin volver a renderizar. `css()`
//! entrega las reglas de los dos temas en una sola hoja.

use once_cell::sync::Lazy;
use syntect::highlighting::ThemeSet;
use syntect::html::{css_for_theme_with_class_style, ClassStyle, ClassedHTMLGenerator};
use syntect::parsing::SyntaxSet;
use syntect::util::LinesWithEndings;

const CLASS_STYLE: ClassStyle = ClassStyle::SpacedPrefixed { prefix: "hl-" };
const LIGHT_THEME: &str = "InspiredGitHub";
const DARK_THEME: &str = "base16-ocean.dark";

static SYNTAXES: Lazy<SyntaxSet> = Lazy::new(SyntaxSet::load_defaults_newlines);

/// Nombres que la gente escribe en los fences y que syntect no conoce como token.
const ALIASES: &[(&str, &str)] = &[
    ("sh", "bash"),
    ("shell", "bash"),
    ("zsh", "bash"),
    ("console", "bash"),
    ("js", "javascript"),
    ("ts", "javascript"),
    ("typescript", "javascript"),
    ("jsonc", "json"),
    ("yml", "yaml"),
    ("py", "python"),
    ("rs", "rust"),
    ("golang", "go"),
    ("c++", "cpp"),
    ("dockerfile", "bash"),
];

/// Devuelve el HTML coloreado del codigo, o `None` si el lenguaje no se conoce.
///
/// Sin lenguaje declarado no se adivina: adivinar sobre tres lineas acierta
/// poco y un coloreado equivocado se nota mas que ninguno.
pub fn highlight(code: &str, lang: &str) -> Option<String> {
    let token = ALIASES
        .iter()
        .find(|(alias, _)| alias.eq_ignore_ascii_case(lang))
        .map_or(lang, |(_, real)| real);
    let syntax = SYNTAXES.find_syntax_by_token(token)?;
    let mut generator = ClassedHTMLGenerator::new_with_class_style(syntax, &SYNTAXES, CLASS_STYLE);
    for line in LinesWithEndings::from(code) {
        generator
            .parse_html_for_line_which_includes_newline(line)
            .ok()?;
    }
    Some(generator.finalize())
}

/// Hoja de estilos de los dos temas: claro por defecto, oscuro bajo
/// `:root[data-theme="dark"]`.
pub fn css() -> String {
    let themes = ThemeSet::load_defaults();
    let light = css_for_theme_with_class_style(&themes.themes[LIGHT_THEME], CLASS_STYLE)
        .unwrap_or_default();
    let dark =
        css_for_theme_with_class_style(&themes.themes[DARK_THEME], CLASS_STYLE).unwrap_or_default();
    format!(
        "{}\n{}",
        strip_background(&light),
        scope_dark(&strip_background(&dark))
    )
}

/// El fondo del bloque lo pone el tema de la interfaz, no el de syntect.
fn strip_background(css: &str) -> String {
    css.lines()
        .filter(|line| !line.trim_start().starts_with("background-color"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Antepone el selector del tema oscuro a cada regla.
fn scope_dark(css: &str) -> String {
    css.lines()
        .map(|line| {
            if line.trim_start().starts_with('.') {
                line.split(',')
                    .map(|sel| format!(":root[data-theme=\"dark\"] {}", sel.trim()))
                    .collect::<Vec<_>>()
                    .join(", ")
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lenguaje_conocido_sale_con_clases() {
        let html = highlight("fn main() {}\n", "rust").unwrap();
        assert!(html.contains("class=\"hl-"), "{html}");
    }

    #[test]
    fn alias_comunes() {
        assert!(highlight("echo hola\n", "sh").is_some());
        assert!(highlight("{\"a\": 1}\n", "jsonc").is_some());
    }

    #[test]
    fn lenguaje_desconocido_devuelve_none() {
        assert!(highlight("foo", "noexiste").is_none());
    }

    #[test]
    fn css_trae_los_dos_temas() {
        let css = css();
        assert!(css.contains(".hl-"));
        assert!(css.contains(":root[data-theme=\"dark\"] .hl-"));
    }
}
