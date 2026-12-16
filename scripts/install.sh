#!/usr/bin/env bash
# Instala mdreader para el usuario actual: el binario en ~/.local/bin, el
# lanzador en ~/.local/share/applications y los iconos en el tema hicolor.
# Registra mdreader como manejador de text/markdown para que el doble clic
# desde Archivos abra el archivo; con --no-default-handler no lo toma.
# No pide root salvo --use-dnf o --use-apt, que instalan las dependencias de
# WebKitGTK. --uninstall deja intacto el estado en ~/.local/state.
set -Eeuo pipefail

APP_NAME="mdreader"
PROJECT_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
INSTALL_DIR="${INSTALL_DIR:-$HOME/.local/bin}"
APPLICATIONS_DIR="${APPLICATIONS_DIR:-$DATA_HOME/applications}"
ICON_ROOT="${ICON_ROOT:-$DATA_HOME/icons/hicolor}"
BIN="$INSTALL_DIR/$APP_NAME"
DESKTOP_FILE="$APPLICATIONS_DIR/$APP_NAME.desktop"
ICON_SIZES=(32 128 256)

FEDORA_DEPS=(webkit2gtk4.1-devel gtk3-devel libsoup3-devel librsvg2-devel)
DEBIAN_DEPS=(libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev librsvg2-dev)
SET_DEFAULT=1
USE_DEPS=""

log()  { printf '\n==> %s\n' "$*"; }
warn() { printf 'aviso: %s\n' "$*" >&2; }
die()  { printf 'error: %s\n' "$*" >&2; exit 1; }

usage() {
  cat <<EOF
uso: $0 [opciones]

  --use-dnf            instala las dependencias de WebKitGTK con dnf (pide sudo)
  --use-apt            instala las dependencias de WebKitGTK con apt-get (pide sudo)
  --no-default-handler no registra mdreader como manejador por defecto de .md
  --uninstall          quita el binario, el lanzador y los iconos
  -h, --help           esta ayuda

Entorno: INSTALL_DIR, APPLICATIONS_DIR, ICON_ROOT, MDREADER_BINARY
(MDREADER_BINARY permite instalar un binario ya compilado sin volver a buildear).
EOF
}

refresh_desktop_caches() {
  command -v update-desktop-database >/dev/null 2>&1 && \
    update-desktop-database "$APPLICATIONS_DIR" >/dev/null 2>&1 || true
  command -v gtk-update-icon-cache >/dev/null 2>&1 && \
    gtk-update-icon-cache -tqf "$ICON_ROOT" >/dev/null 2>&1 || true
}

register_mime() {
  command -v xdg-mime >/dev/null 2>&1 || {
    warn "no se encontro xdg-mime: el lanzador queda instalado pero sin asociacion por defecto"
    return 0
  }
  for mime in text/markdown text/x-markdown; do
    xdg-mime default "$APP_NAME.desktop" "$mime" || \
      warn "no se pudo asociar $mime a $APP_NAME.desktop"
  done
}

install_icons() {
  log "Instalando iconos en $ICON_ROOT"
  mkdir -p "$ICON_ROOT"
  local size src dest
  for size in "${ICON_SIZES[@]}"; do
    src="$PROJECT_ROOT/app/icons/${size}x${size}.png"
    [ -f "$src" ] || die "falta el icono $src"
    dest="$ICON_ROOT/${size}x${size}/apps"
    mkdir -p "$dest"
    cp -f "$src" "$dest/$APP_NAME.png"
  done
}

install_desktop() {
  log "Instalando el lanzador en $DESKTOP_FILE"
  mkdir -p "$APPLICATIONS_DIR"
  cat > "$DESKTOP_FILE" <<EOF
[Desktop Entry]
Type=Application
Version=1.0
Name=mdreader
GenericName=Lector de Markdown
Comment=Lee archivos Markdown con indice, imagenes y navegacion entre documentos
Exec="$BIN" %F
TryExec=$BIN
Icon=$APP_NAME
Terminal=false
Categories=Office;Viewer;
MimeType=text/markdown;text/x-markdown;
Keywords=markdown;md;lector;documento;readme;
StartupNotify=true
StartupWMClass=mdreader
EOF
  chmod 755 "$DESKTOP_FILE"
  refresh_desktop_caches
  if [ "$SET_DEFAULT" -eq 1 ]; then
    log "Registrando mdreader como manejador de text/markdown"
    register_mime
  fi
  if command -v desktop-file-validate >/dev/null 2>&1; then
    desktop-file-validate "$DESKTOP_FILE" || warn "desktop-file-validate reporto un aviso"
  fi
}

install_binary() {
  local source_bin="${MDREADER_BINARY:-}"
  if [ -z "$source_bin" ]; then
    command -v cargo >/dev/null 2>&1 || \
      die "no se encontro cargo. Instala Rust o usa MDREADER_BINARY=/ruta/al/binario"
    if [ ! -s "$PROJECT_ROOT/ui/vendor/katex.min.js" ] || \
       [ ! -s "$PROJECT_ROOT/ui/vendor/mermaid.min.js" ]; then
      log "Descargando KaTeX y Mermaid (una sola vez)"
      "$PROJECT_ROOT/scripts/fetch-vendor.sh"
    fi
    log "Compilando mdreader en release"
    (cd "$PROJECT_ROOT" && cargo build --release -p mdreader)
    source_bin="$PROJECT_ROOT/target/release/$APP_NAME"
  fi
  [ -x "$source_bin" ] || die "el binario $source_bin no existe o no es ejecutable"
  log "Instalando el binario en $BIN"
  mkdir -p "$INSTALL_DIR"
  install -m 755 "$source_bin" "$BIN"
}

clean_mime_list() {
  local file="$1"
  [ -f "$file" ] || return 0
  local tmp
  tmp="$(mktemp)"
  awk -v app="$APP_NAME.desktop" '
    {
      if (index($0, app) > 0 && index($0, "=") > 0) {
        eq = index($0, "=")
        key = substr($0, 1, eq - 1)
        val = substr($0, eq + 1)
        n = split(val, apps, ";")
        out = ""
        for (i = 1; i <= n; i++) {
          if (apps[i] != "" && apps[i] != app) out = out apps[i] ";"
        }
        if (out != "") print key "=" out
        next
      }
      print
    }
  ' "$file" > "$tmp"
  if ! cmp -s "$file" "$tmp"; then
    cat "$tmp" > "$file"
  fi
  rm -f "$tmp"
}

uninstall() {
  log "Quitando $APP_NAME"
  pkill -x "$APP_NAME" 2>/dev/null || true
  rm -f "$BIN" "$DESKTOP_FILE"
  local size
  for size in "${ICON_SIZES[@]}"; do
    rm -f "$ICON_ROOT/${size}x${size}/apps/$APP_NAME.png"
  done
  rmdir "$ICON_ROOT/${size}x${size}/apps" 2>/dev/null || true
  clean_mime_list "${XDG_CONFIG_HOME:-$HOME/.config}/mimeapps.list"
  clean_mime_list "$DATA_HOME/applications/mimeapps.list"
  refresh_desktop_caches
  printf '\nEliminado:\n  %s\n  %s\n  %s/*/apps/%s.png\n' "$BIN" "$DESKTOP_FILE" "$ICON_ROOT" "$APP_NAME"
  printf '\nEl estado de lectura en ~/.local/state/mdreader-rs quedo intacto.\n'
}

ensure_deps() {
  case "$USE_DEPS" in
    dnf)
      command -v dnf >/dev/null 2>&1 || die "--use-dnf pero no hay dnf en el sistema"
      log "Instalando dependencias con dnf"
      sudo dnf install -y "${FEDORA_DEPS[@]}"
      ;;
    apt)
      command -v apt-get >/dev/null 2>&1 || die "--use-apt pero no hay apt-get en el sistema"
      log "Instalando dependencias con apt-get"
      sudo apt-get update
      sudo apt-get install -y "${DEBIAN_DEPS[@]}"
      ;;
  esac
}

report() {
  printf '\nInstalado:\n'
  printf '  binario   %s\n' "$BIN"
  printf '  lanzador  %s\n' "$DESKTOP_FILE"
  printf '  iconos    %s/*/apps/%s.png\n' "$ICON_ROOT" "$APP_NAME"
  local handler=""
  command -v xdg-mime >/dev/null 2>&1 && \
    handler="$(xdg-mime query default text/markdown 2>/dev/null || true)"
  printf '  handler   text/markdown -> %s\n' "${handler:-(ninguno)}"
  case ":$PATH:" in
    *":$INSTALL_DIR:"*) ;;
    *)
      printf '\nAgrega esto a tu ~/.profile o ~/.zshrc para que `%s` resuelva:\n' "$APP_NAME"
      printf '  export PATH="%s:$PATH"\n' "$INSTALL_DIR"
      ;;
  esac
  printf '\nProbalo: %s %s\n' "$APP_NAME" "$PROJECT_ROOT/core/tests/fixtures/completo.md"
  printf 'Desinstalalo con: %s --uninstall\n' "$0"
}

main() {
  while [ $# -gt 0 ]; do
    case "$1" in
      --use-dnf)            USE_DEPS="dnf" ;;
      --use-apt)            USE_DEPS="apt" ;;
      --no-default-handler) SET_DEFAULT=0 ;;
      --uninstall)          uninstall; return 0 ;;
      -h|--help)            usage; return 0 ;;
      *)                    die "argumento desconocido: $1" ;;
    esac
    shift
  done

  ensure_deps
  install_binary
  install_icons
  install_desktop
  report
}

main "$@"
