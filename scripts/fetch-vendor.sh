#!/usr/bin/env bash
# Descarga KaTeX y Mermaid a ui/vendor/.
#
# No se cargan de un CDN en tiempo de ejecucion: el lector bloquea la red, asi
# que un script remoto seria justo lo que el bloqueo rompe. Se bajan una vez
# y Tauri los embebe en el binario. ui/vendor/ esta en .gitignore.
set -euo pipefail

KATEX_VERSION="0.16.22"
MERMAID_VERSION="11.12.0"
CDN="https://cdn.jsdelivr.net/npm"

root="$(cd "$(dirname "$0")/.." && pwd)"
vendor="$root/ui/vendor"
mkdir -p "$vendor/fonts"

fetch() {
  local url="$1" dest="$2"
  if [[ -s "$dest" ]]; then
    return
  fi
  curl --fail --silent --show-error --location --retry 2 "$url" -o "$dest.part"
  mv "$dest.part" "$dest"
}

katex="$CDN/katex@$KATEX_VERSION/dist"
fetch "$katex/katex.min.js" "$vendor/katex.min.js"
fetch "$katex/katex.min.css" "$vendor/katex.min.css"
# Solo woff2: WebKitGTK lo soporta y katex.min.css lo pide primero.
for font in $(grep -oE 'fonts/KaTeX_[A-Za-z0-9_-]+\.woff2' "$vendor/katex.min.css" | sort -u); do
  fetch "$katex/$font" "$vendor/$font"
done
echo "KaTeX $KATEX_VERSION"

fetch "$CDN/mermaid@$MERMAID_VERSION/dist/mermaid.min.js" "$vendor/mermaid.min.js"
echo "Mermaid $MERMAID_VERSION"
