# mdreader

Lector de Markdown de escritorio para Linux (Fedora y distros basadas en Debian), escrito en Rust.
Doble clic en un `.md` y se abre como un documento: índice lateral, fórmulas, diagramas, búsqueda y
navegación entre archivos.

Es un lector primero. La edición existe, pero como un modo aparte que se activa a propósito.

> En desarrollo. Es la reescritura en Rust de la versión en Python con PySide6.

## Qué va a hacer

| | |
|---|---|
| **Inicio** | Al abrir sin archivo muestra los recientes, con cuánto leíste de cada uno; arrastrar un `.md` lo abre |
| **Índice** | Árbol de encabezados que resalta la sección que estás leyendo |
| **Paleta** | `Ctrl+K` para ir a un encabezado, abrir un archivo o ejecutar cualquier comando |
| **Búsqueda** | `Ctrl+F` con contador, resaltado y opción de distinguir mayúsculas |
| **Render** | GFM completo, fórmulas con KaTeX, diagramas con Mermaid, código con colores |
| **Live reload** | Guardas en tu editor y la vista se actualiza sin perder el scroll |
| **Memoria** | Vuelve a las pestañas de la última vez y a donde dejaste cada documento |
| **Exportar** | A PDF con `Ctrl+P`, sin cortar tablas ni bloques de código |
| **Editar** | Modo opcional con vista previa en vivo (`Ctrl+E`) |
| **Sin red** | Nada se carga de internet; las imágenes remotas se bloquean salvo que las permitas |

Atajos: `Ctrl+O` abrir · `Ctrl+Shift+O` abrir carpeta · `Ctrl+K` paleta · `Ctrl+F` buscar ·
`Ctrl+E` leer / editar · `Ctrl+S` guardar · `Ctrl+P` exportar a PDF ·
`Enter` / `Shift+Enter` siguiente y anterior en la búsqueda · `Esc` cerrar ·
`Ctrl+W` cerrar pestaña · `Ctrl+Tab` cambiar de pestaña · `Alt+←/→` atrás y adelante ·
`Ctrl+B` panel · `Ctrl+Shift+W` ancho completo · `Ctrl+±` / `Ctrl+0` zoom · `Ctrl+Shift+T` tema.

## Instalación

```bash
./scripts/install.sh
```

Compila en release y deja el binario en `~/.local/bin/mdreader`, el lanzador en
`~/.local/share/applications/mdreader.desktop` y los iconos en el tema hicolor. Registra mdreader como
manejador por defecto de `text/markdown` y `text/x-markdown` para que el doble clic en un `.md` lo abra.

Opciones: `--no-default-handler` instala el lanzador sin tomar el doble clic; `--use-dnf` y `--use-apt`
instalan las dependencias de WebKitGTK (piden sudo); `--uninstall` quita binario, lanzador, iconos y las
asociaciones, sin tocar el estado de lectura en `~/.local/state/mdreader-rs`.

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
Los comandos que leen y renderizan documentos corren fuera del hilo de la ventana para que un archivo
grande no la trabe.

## Decisiones de diseño

### Tauri y no una interfaz nativa

Un lector de Markdown fiel necesita un motor web: sin él no hay KaTeX, ni Mermaid, ni el HTML crudo que
traen los READMEs reales (`<p align="center">`, `<details>`, badges). Tauri usa el WebKitGTK del sistema,
así que el binario pesa pocos megas en vez de arrastrar un Chromium entero.

### Sin CDN

KaTeX y Mermaid se descargan una vez con `scripts/fetch-vendor.sh` y quedan dentro del binario. El lector
bloquea la red, así que cargarlos de un CDN sería justo lo que el bloqueo rompe.

### Imágenes locales por un protocolo propio, remotas bloqueadas

Las imágenes locales no se cargan con `file://`: se piden por `mdimg://`, cuyo manejador solo entrega
archivos con extensión de imagen, así que un documento no puede usarlo para leer otra cosa del disco.
Las remotas se reescriben a `mdremote:` en el núcleo, un esquema que la CSP no permite, y no generan
ninguna petición hasta que se permiten para ese documento; el permiso queda recordado en el estado. Así
un píxel de seguimiento no sabe cuándo abriste el archivo.

### Los links pasan por Rust

La interfaz no tiene permisos de plugins. Abrir un link, un archivo o el diálogo de abrir es un comando
de Rust que decide qué se permite: los `.md` se abren adentro, la web va al navegador y un ejecutable
nunca se lanza desde un documento.

### Estado en `~/.local/state`

La posición de cada documento, los recientes, las preferencias y las pestañas se guardan en
`~/.local/state/mdreader-rs/state.json`: es estado y no configuración, y borrarlo solo pierde historial. Se
escribe a un temporal que después se renombra, y si al leerlo está roto se aparta como `.roto` en vez de
impedir que el lector abra.

### La recarga en vivo vigila carpetas, no archivos

Casi todos los editores guardan escribiendo un temporal y renombrándolo encima. Eso cambia el inodo, y un
vigilante puesto sobre el archivo deja de recibir eventos después del primer guardado. Por eso se vigila la
carpeta de cada documento abierto, y la ráfaga de eventos de un guardado se junta en un solo aviso.

### Abrir carpeta abre su primer documento

El lector no tiene un estado de carpeta abierta: elegir una carpeta abre su primer `.md` (con `README`
primero) y el panel lateral muestra el resto de documentos de esa carpeta.

### Una sola lista de comandos

Los atajos, los botones y la paleta llaman al mismo registro de comandos con nombre, atajo y acción, así
agregar uno queda disponible en los tres lugares. La paleta busca sin distinguir tildes ni mayúsculas
sobre los encabezados del documento, los archivos recientes y de la carpeta, y los comandos; los prefijos
`#`, `@` y `>` limitan la búsqueda a uno de esos grupos.

### Instalación por usuario y asociación MIME

El instalador no necesita root: deja el binario en `~/.local/bin`, el lanzador en `~/.local/share/applications`
y los iconos en `hicolor`; la asociación se hace con `xdg-mime default` sobre `text/markdown` y
`text/x-markdown`. La desinstalación borra también esas entradas de `mimeapps.list` y conserva el estado
de lectura.

### Ancho de la hoja y columnas ajustables

En lectura, el ancho de la hoja se ajusta arrastrando sus bordes laterales (o con el teclado: `←/→`
mueven 24 px y `Home` vuelve a 760 px). En edición se arrastra el divisor entre fuente y vista previa,
y en todo el marco el borde del panel lateral. Los tres anchos se recuerdan en las preferencias.

### Editor con `textarea` y resaltado propio

No se vendorizó CodeMirror 6: para un lector que edita de vez en cuando, un `textarea` transparente sobre
un `<pre>` coloreado y una columna de números de línea pesa mucho menos y no agrega bundler ni otra
dependencia. La vista previa se renderiza en Rust con `render_source` y un debounce corto; guardar escribe
el archivo y devuelve el documento ya renderizado. Si el archivo cambia en disco con cambios propios se
ofrece recargar o conservar, y el live reload solo actualiza cuando no hay nada sin guardar.

### Buscar no toca el HTML del documento

La búsqueda recorre los nodos de texto del documento ya renderizado, salta el panel de código, los avisos
y las fórmulas, y envuelve las coincidencias en `span` temporales. Al cerrar o cambiar de pestaña los
desenvuelve y normaliza el texto, así no queda rastro. Por defecto ignora tildes y mayúsculas; `Aa` solo
distingue mayúsculas.

### Exportar a PDF sin diálogo de impresión

Se llama a `webkit_print_operation_print` con el backend de archivo de GTK, a la impresora virtual que
GTK traduce (se resuelve con gettext) y a un `output-uri` porque GTK 3 ignora `output-file`. Antes de
exportar se fuerza el tema claro y se espera a que KaTeX y Mermaid estén dibujados; `print.css` deja solo
la hoja, con A4 y márgenes de 15 mm, y evita cortar tablas, código, figuras y encabezados huérfanos.

### Sin `scrollIntoView`

En WebKitGTK, `scrollIntoView` sobre una fila del índice también desplaza el documento, aunque no sea su
ancestro, y lo manda al final. El panel, la búsqueda y el documento calculan su propio desplazamiento.

### Renderizador DMA-BUF apagado

Con varios drivers WebKitGTK no logra crear sus buffers de GPU y la ventana queda vacía sin ningún error.
La app define `WEBKIT_DISABLE_DMABUF_RENDERER=1` al arrancar, salvo que ya esté definida en el entorno.

## Licencia

MIT
