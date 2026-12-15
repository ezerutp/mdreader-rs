# mdreader

Lector de Markdown de escritorio para Linux (Fedora y distros basadas en Debian), escrito en Rust.
Doble clic en un `.md` y se abre como un documento: índice lateral, fórmulas, diagramas, búsqueda y
navegación entre archivos.

Es un lector primero. La edición existe, pero como un modo aparte que se activa a propósito.

> En desarrollo. Es la reescritura en Rust de la versión en Python con PySide6.

## Qué va a hacer

| | |
|---|---|
| **Inicio** | Al abrir sin archivo muestra los recientes, con cuánto leíste de cada uno |
| **Índice** | Árbol de encabezados que resalta la sección que estás leyendo |
| **Paleta** | `Ctrl+K` para ir a un encabezado, abrir un archivo o ejecutar cualquier comando |
| **Búsqueda** | `Ctrl+F` con contador, resaltado y opción de distinguir mayúsculas |
| **Render** | GFM completo, fórmulas con KaTeX, diagramas con Mermaid, código con colores |
| **Live reload** | Guardas en tu editor y la vista se actualiza sin perder el scroll |
| **Exportar** | A PDF con `Ctrl+P`, sin cortar tablas ni bloques de código |
| **Editar** | Modo opcional con vista previa en vivo (`Ctrl+E`) |
| **Sin red** | Nada se carga de internet; las imágenes remotas se bloquean salvo que las permitas |

## Desarrollo

Dependencias de sistema (WebKitGTK):

```bash
# Fedora
sudo dnf install webkit2gtk4.1-devel gtk3-devel libsoup3-devel librsvg2-devel
# Debian / Ubuntu
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev librsvg2-dev
```

```bash
./scripts/fetch-vendor.sh     # KaTeX y Mermaid a ui/vendor/, una sola vez
cargo test -p mdreader-core   # nucleo, sin ventana
cargo run -p mdreader         # la app
```

## Arquitectura

```
core/     nucleo sin interfaz: Markdown a HTML, saneo, indice, estado
app/      Tauri 2: ventana, archivos, watcher, exportar
ui/       interfaz en HTML, CSS y JS, sin bundler
design/   diseno en FigCraft; los colores se exportan a ui/tokens.css
```

El núcleo no depende de Tauri ni de WebKit, así que sus pruebas corren sin levantar una ventana.

## Decisiones de diseño

### Tauri y no una interfaz nativa

Un lector de Markdown fiel necesita un motor web: sin él no hay KaTeX, ni Mermaid, ni el HTML crudo que
traen los READMEs reales (`<p align="center">`, `<details>`, badges). Tauri usa el WebKitGTK del sistema,
así que el binario pesa pocos megas en vez de arrastrar un Chromium entero.

### Sin CDN

KaTeX y Mermaid se descargan una vez con `scripts/fetch-vendor.sh` y quedan dentro del binario. El lector
bloquea la red, así que cargarlos de un CDN sería justo lo que el bloqueo rompe.

### Renderizador DMA-BUF apagado

Con varios drivers WebKitGTK no logra crear sus buffers de GPU y la ventana queda vacía sin ningún error.
La app define `WEBKIT_DISABLE_DMABUF_RENDERER=1` al arrancar, salvo que ya esté definida en el entorno.

## Licencia

MIT
