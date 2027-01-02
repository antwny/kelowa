#!/bin/sh
set -eu

REPOSITORY="antwny/kelowa"
ARCHIVE="kelowa-linux-x86_64.tar.gz"
RELEASE_URL="https://github.com/$REPOSITORY/releases/latest/download"

INSTALL_LOCALE=${LC_ALL:-${LC_MESSAGES:-${LANGUAGE:-${LANG:-en}}}}
INSTALL_LOCALE=${INSTALL_LOCALE%%:*}
case "$INSTALL_LOCALE" in
    es|es_*|es-*|es.*|es@*|ES|ES_*|ES-*|ES.*|ES@*) INSTALL_LANG=es ;;
    pt|pt_*|pt-*|pt.*|pt@*|PT|PT_*|PT-*|PT.*|PT@*) INSTALL_LANG=pt-BR ;;
    *) INSTALL_LANG=en ;;
esac

case "$INSTALL_LANG" in
es)
    MSG_ERROR="error"
    MSG_LINUX="El instalador nativo de Kelowa solo admite Linux."
    MSG_ARCH="esta versión requiere x86_64; el sistema informa $(uname -m)."
    MSG_USER="ejecuta el instalador como usuario normal, sin sudo."
    MSG_HOME="la variable HOME no está definida."
    MSG_CURL="se necesita curl."
    MSG_TAR="se necesita tar."
    MSG_SHA="se necesita sha256sum."
    MSG_LDD="se necesita ldd para comprobar las bibliotecas gráficas."
    MSG_GREP="se necesita grep."
    MSG_AWK="se necesita awk."
    MSG_BIN="XDG_BIN_HOME debe ser una ruta absoluta."
    MSG_DATA="XDG_DATA_HOME debe ser una ruta absoluta."
    MSG_HOME_PATH="el directorio de ejecutables debe estar dentro de HOME."
    MSG_STAGE="no se pudo crear un directorio temporal."
    MSG_DOWNLOAD="Descargando la última versión estable de GitHub…"
    MSG_RELEASE="no hay una versión estable disponible o falló la descarga."
    MSG_CHECKSUM_DOWNLOAD="no se pudo descargar la suma de verificación."
    MSG_CHECKSUM_NAME="el archivo SHA-256 no identifica el archivo esperado."
    MSG_CHECKSUM_FORMAT="la suma SHA-256 no tiene un formato válido."
    MSG_CHECKSUM_LENGTH="la suma SHA-256 debe tener 64 caracteres."
    MSG_CHECKSUM_FAILED="no coincide SHA-256; se descartó el archivo."
    MSG_ARCHIVE="no se pudo leer el archivo verificado."
    MSG_MEMBER="el archivo contiene una ruta inesperada:"
    MSG_SPECIAL="el archivo contiene un enlace o archivo especial."
    MSG_EXTRACT="el archivo contiene rutas no permitidas."
    MSG_BINARY="la versión no incluye un ejecutable de Kelowa."
    MSG_VERSION="el archivo VERSION no es válido."
    MSG_COMPAT="el ejecutable no es compatible con este sistema Linux."
    MSG_LIBS="faltan bibliotecas gráficas necesarias. Consulta docs/INSTALL.md."
    MSG_VERSION_CHECK="Kelowa no pudo validar su versión instalada."
    MSG_INSTALL="Instalando la versión"
    MSG_SYMLINK="es un enlace simbólico; no se modificó su destino."
    MSG_INSTALLED="instalado en"
    MSG_NO_ROOT="No se usaron permisos de administrador."
    MSG_PATH="añade la carpeta de ejecutables a PATH para ejecutar Kelowa desde la terminal:"
    MSG_UNKNOWN="argumento de instalación desconocido:"
    MSG_WRITE="no se puede escribir en:"
    ;;
pt-BR)
    MSG_ERROR="erro"
    MSG_LINUX="O instalador nativo do Kelowa só é compatível com Linux."
    MSG_ARCH="esta versão requer x86_64; o sistema informa $(uname -m)."
    MSG_USER="execute o instalador como usuário comum, sem sudo."
    MSG_HOME="a variável HOME não está definida."
    MSG_CURL="curl é necessário."
    MSG_TAR="tar é necessário."
    MSG_SHA="sha256sum é necessário."
    MSG_LDD="ldd é necessário para verificar as bibliotecas gráficas."
    MSG_GREP="grep é necessário."
    MSG_AWK="awk é necessário."
    MSG_BIN="XDG_BIN_HOME deve ser um caminho absoluto."
    MSG_DATA="XDG_DATA_HOME deve ser um caminho absoluto."
    MSG_HOME_PATH="o diretório de executáveis deve estar dentro de HOME."
    MSG_STAGE="não foi possível criar um diretório temporário."
    MSG_DOWNLOAD="Baixando a versão estável mais recente do GitHub…"
    MSG_RELEASE="não há versão estável disponível ou o download falhou."
    MSG_CHECKSUM_DOWNLOAD="não foi possível baixar o arquivo de verificação SHA-256."
    MSG_CHECKSUM_NAME="o arquivo SHA-256 não identifica o arquivo esperado."
    MSG_CHECKSUM_FORMAT="o resumo SHA-256 tem formato inválido."
    MSG_CHECKSUM_LENGTH="o resumo SHA-256 deve conter 64 caracteres."
    MSG_CHECKSUM_FAILED="a verificação SHA-256 falhou; o arquivo foi descartado."
    MSG_ARCHIVE="não foi possível ler o arquivo verificado."
    MSG_MEMBER="o arquivo contém um caminho inesperado:"
    MSG_SPECIAL="o arquivo contém um link ou arquivo especial."
    MSG_EXTRACT="o arquivo contém um caminho não permitido."
    MSG_BINARY="a versão não inclui um executável do Kelowa."
    MSG_VERSION="o arquivo VERSION é inválido."
    MSG_COMPAT="o executável não é compatível com este sistema Linux."
    MSG_LIBS="faltam bibliotecas gráficas necessárias. Consulte docs/INSTALL.md."
    MSG_VERSION_CHECK="o Kelowa não conseguiu validar sua versão instalada."
    MSG_INSTALL="Instalando a versão"
    MSG_SYMLINK="é um link simbólico; o destino não foi modificado."
    MSG_INSTALLED="instalado em"
    MSG_NO_ROOT="Nenhum privilégio de administrador foi usado."
    MSG_PATH="adicione a pasta de executáveis ao PATH para executar o Kelowa pelo terminal:"
    MSG_UNKNOWN="argumento de instalação desconhecido:"
    MSG_WRITE="não é possível gravar em:"
    ;;
*)
    MSG_ERROR="error"
    MSG_LINUX="Kelowa's native installer supports Linux only."
    MSG_ARCH="this release requires x86_64; this system reports $(uname -m)."
    MSG_USER="run this installer as your desktop user, without sudo."
    MSG_HOME="HOME is not set."
    MSG_CURL="curl is required."
    MSG_TAR="tar is required."
    MSG_SHA="sha256sum is required."
    MSG_LDD="ldd is required to check graphics libraries."
    MSG_GREP="grep is required."
    MSG_AWK="awk is required."
    MSG_BIN="XDG_BIN_HOME must be an absolute path."
    MSG_DATA="XDG_DATA_HOME must be an absolute path."
    MSG_HOME_PATH="the binary directory must be inside HOME."
    MSG_STAGE="cannot create a temporary directory."
    MSG_DOWNLOAD="Downloading the latest stable GitHub release…"
    MSG_RELEASE="no stable release is available, or the download failed."
    MSG_CHECKSUM_DOWNLOAD="the SHA-256 file could not be downloaded."
    MSG_CHECKSUM_NAME="the SHA-256 file does not name the expected archive."
    MSG_CHECKSUM_FORMAT="the SHA-256 digest is malformed."
    MSG_CHECKSUM_LENGTH="the SHA-256 digest must contain 64 characters."
    MSG_CHECKSUM_FAILED="SHA-256 verification failed; the archive was discarded."
    MSG_ARCHIVE="the verified archive could not be read."
    MSG_MEMBER="unexpected archive path:"
    MSG_SPECIAL="the archive contains a link or special file."
    MSG_EXTRACT="the archive contains a path that is not allowed."
    MSG_BINARY="the release does not contain a Kelowa executable."
    MSG_VERSION="the VERSION file is invalid."
    MSG_COMPAT="the executable is not compatible with this Linux system."
    MSG_LIBS="required graphics libraries are missing. See docs/INSTALL.md."
    MSG_VERSION_CHECK="Kelowa could not verify its installed version."
    MSG_INSTALL="Installing version"
    MSG_SYMLINK="is a symlink; refusing to replace or modify its target."
    MSG_INSTALLED="installed at"
    MSG_NO_ROOT="No root access was used."
    MSG_PATH="add the binary directory to PATH to run Kelowa from a terminal:"
    MSG_UNKNOWN="unknown installer argument:"
    MSG_WRITE="cannot write to:"
    ;;
esac

say() { printf '%s\n' "Kelowa: $*"; }
fail() { say "$MSG_ERROR: $*" >&2; exit 1; }

if [ "${1:-}" = "--help" ] || [ "${1:-}" = "-h" ]; then
    case "$INSTALL_LANG" in
    es)
    cat <<'HELP'
Instalador de Kelowa para Linux (x86_64)
Uso: curl -fsSL https://raw.githubusercontent.com/antwny/kelowa/main/install.sh | sh

Instala Kelowa en ~/.local sin permisos de administrador. Comprueba el archivo
SHA-256 antes de extraerlo y conserva la versión anterior como kelowa.previous.
HELP
    ;;
    pt-BR)
    cat <<'HELP'
Instalador do Kelowa para Linux (x86_64)
Uso: curl -fsSL https://raw.githubusercontent.com/antwny/kelowa/main/install.sh | sh

Instala o Kelowa em ~/.local sem privilégios de administrador. Verifica o arquivo
SHA-256 antes de extrair e mantém a versão anterior como kelowa.previous.
HELP
    ;;
    *)
    cat <<'HELP'
Kelowa user installer (Linux x86_64)
Usage: curl -fsSL https://raw.githubusercontent.com/antwny/kelowa/main/install.sh | sh

Installs into ~/.local without root. The release archive is checked against its
SHA-256 file before extraction. Existing binaries are preserved as kelowa.previous.
HELP
    ;;
    esac
    exit 0
fi
[ "$#" -eq 0 ] || fail "$MSG_UNKNOWN $1"
[ "$(uname -s)" = "Linux" ] || fail "$MSG_LINUX"
[ "$(uname -m)" = "x86_64" ] || fail "$MSG_ARCH"
[ "$(id -u)" -ne 0 ] || fail "$MSG_USER"
[ -n "${HOME:-}" ] || fail "$MSG_HOME"
command -v curl >/dev/null 2>&1 || fail "$MSG_CURL"
command -v tar >/dev/null 2>&1 || fail "$MSG_TAR"
command -v sha256sum >/dev/null 2>&1 || fail "$MSG_SHA"
command -v ldd >/dev/null 2>&1 || fail "$MSG_LDD"
command -v grep >/dev/null 2>&1 || fail "$MSG_GREP"
command -v awk >/dev/null 2>&1 || fail "$MSG_AWK"

BIN_DIR=${XDG_BIN_HOME:-"$HOME/.local/bin"}
DATA_HOME=${XDG_DATA_HOME:-"$HOME/.local/share"}
case "$BIN_DIR" in /*) ;; *) fail "$MSG_BIN" ;; esac
case "$DATA_HOME" in /*) ;; *) fail "$MSG_DATA" ;; esac
case "$BIN_DIR/" in "$HOME"/*) ;; *) fail "$MSG_HOME_PATH" ;; esac
mkdir -p "$BIN_DIR" "$DATA_HOME"
[ -w "$BIN_DIR" ] || fail "$MSG_WRITE $BIN_DIR"
[ -w "$DATA_HOME" ] || fail "$MSG_WRITE $DATA_HOME"

STAGE=$(mktemp -d "${TMPDIR:-/tmp}/kelowa-install.XXXXXX") || fail "$MSG_STAGE"
cleanup() {
    rm -rf "$STAGE"
    rm -f "$BIN_DIR/.kelowa-new.$$" "$BIN_DIR/.kelowa-previous.$$"
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM

say "$MSG_DOWNLOAD"
curl --fail --location --silent --retry 2 --connect-timeout 20 \
    --max-time 300 --max-filesize 262144000 "$RELEASE_URL/$ARCHIVE" -o "$STAGE/$ARCHIVE" \
    || fail "$MSG_RELEASE"
curl --fail --location --silent --retry 2 --connect-timeout 20 \
    --max-time 60 --max-filesize 32768 "$RELEASE_URL/$ARCHIVE.sha256" -o "$STAGE/$ARCHIVE.sha256" \
    || fail "$MSG_CHECKSUM_DOWNLOAD"

EXPECTED=$(awk -v name="$ARCHIVE" '$2 == name || $2 == "*" name { print $1; found++ } END { if (found != 1) exit 1 }' "$STAGE/$ARCHIVE.sha256") \
    || fail "$MSG_CHECKSUM_NAME"
case "$EXPECTED" in
    *[!0123456789abcdefABCDEF]*|'') fail "$MSG_CHECKSUM_FORMAT" ;;
esac
[ "${#EXPECTED}" -eq 64 ] || fail "$MSG_CHECKSUM_LENGTH"
(cd "$STAGE" && printf '%s  %s\n' "$EXPECTED" "$ARCHIVE" | sha256sum --check --status) \
    || fail "$MSG_CHECKSUM_FAILED"

ENTRIES=$(tar -tzf "$STAGE/$ARCHIVE" 2>/dev/null) || fail "$MSG_ARCHIVE"
printf '%s\n' "$ENTRIES" | while IFS= read -r entry; do
    case "$entry" in
        kelowa|VERSION|io.github.antwny.Kelowa.svg|io.github.antwny.Kelowa.desktop|io.github.antwny.Kelowa.metainfo.xml|io.github.antwny.Kelowa.xml) ;;
        *) say "$MSG_ERROR: $MSG_MEMBER $entry" >&2; exit 1 ;;
    esac
done || fail "$MSG_EXTRACT"
tar -tvzf "$STAGE/$ARCHIVE" 2>/dev/null | while IFS= read -r line; do
    case "$line" in -*) ;; *) say "$MSG_ERROR: $MSG_SPECIAL" >&2; exit 1 ;; esac
done || fail "$MSG_EXTRACT"

mkdir "$STAGE/unpacked"
tar -xzf "$STAGE/$ARCHIVE" -C "$STAGE/unpacked" --no-same-owner --no-same-permissions 2>/dev/null || fail "$MSG_EXTRACT"
[ -x "$STAGE/unpacked/kelowa" ] || fail "$MSG_BINARY"
VERSION=$(cat "$STAGE/unpacked/VERSION")
case "$VERSION" in
    *[!0-9.]*|'') fail "$MSG_VERSION" ;;
esac
ldd "$STAGE/unpacked/kelowa" >"$STAGE/dependencies.txt" 2>&1 \
    || fail "$MSG_COMPAT"
if grep -q 'not found' "$STAGE/dependencies.txt"; then
    cat "$STAGE/dependencies.txt" >&2
    fail "$MSG_LIBS"
fi
"$STAGE/unpacked/kelowa" --version | grep -q "Kelowa $VERSION$" \
    || fail "$MSG_VERSION_CHECK"

say "$MSG_INSTALL v$VERSION…"
install -m 0755 "$STAGE/unpacked/kelowa" "$BIN_DIR/.kelowa-new.$$"
if [ -L "$BIN_DIR/kelowa" ]; then
    fail "$BIN_DIR/kelowa $MSG_SYMLINK"
fi
if [ -f "$BIN_DIR/kelowa" ]; then
    cp -p "$BIN_DIR/kelowa" "$BIN_DIR/.kelowa-previous.$$"
    mv -f "$BIN_DIR/.kelowa-previous.$$" "$BIN_DIR/kelowa.previous"
fi
mv -f "$BIN_DIR/.kelowa-new.$$" "$BIN_DIR/kelowa"

ICON_DIR="$DATA_HOME/icons/hicolor/scalable/apps"
APP_DIR="$DATA_HOME/applications"
META_DIR="$DATA_HOME/metainfo"
install -Dm 0644 "$STAGE/unpacked/io.github.antwny.Kelowa.svg" "$ICON_DIR/io.github.antwny.Kelowa.svg"
install -Dm 0644 "$STAGE/unpacked/io.github.antwny.Kelowa.metainfo.xml" "$META_DIR/io.github.antwny.Kelowa.metainfo.xml"
if [ -f "$STAGE/unpacked/io.github.antwny.Kelowa.xml" ]; then
    install -Dm 0644 "$STAGE/unpacked/io.github.antwny.Kelowa.xml" "$DATA_HOME/mime/packages/io.github.antwny.Kelowa.xml"
else
    mkdir -p "$DATA_HOME/mime/packages"
    cat > "$DATA_HOME/mime/packages/io.github.antwny.Kelowa.xml" <<'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<mime-info xmlns="http://www.freedesktop.org/standards/shared-mime-info">
  <mime-type type="application/vnd.appimage">
    <comment>AppImage application</comment>
    <glob pattern="*.AppImage" weight="80"/>
    <glob pattern="*.appimage" weight="80"/>
  </mime-type>
  <mime-type type="application/x-alpm-package">
    <comment>Pacman package</comment>
    <glob pattern="*.pkg.tar.zst" weight="80"/>
    <glob pattern="*.pkg.tar.xz" weight="80"/>
    <glob pattern="*.pkg.tar.gz" weight="80"/>
  </mime-type>
</mime-info>
EOF
fi
install -Dm 0644 "$STAGE/unpacked/io.github.antwny.Kelowa.desktop" "$APP_DIR/io.github.antwny.Kelowa.desktop"
DESKTOP_BIN=$(printf '%s' "$BIN_DIR/kelowa" | sed 's/[\\&|]/\\&/g')
DESKTOP_ICON=$(printf '%s' "$ICON_DIR/io.github.antwny.Kelowa.svg" | sed 's/[\\&|]/\\&/g')
sed -i "s|^Exec=kelowa %F$|Exec=\"$DESKTOP_BIN\" %F|; s|^TryExec=kelowa$|TryExec=$DESKTOP_BIN|; s|^Icon=io.github.antwny.Kelowa$|Icon=$DESKTOP_ICON|" \
    "$APP_DIR/io.github.antwny.Kelowa.desktop"
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$APP_DIR" >/dev/null 2>&1 || true
fi
if command -v update-mime-database >/dev/null 2>&1; then
    update-mime-database "$DATA_HOME/mime" >/dev/null 2>&1 || true
fi

say "$MSG_INSTALLED $BIN_DIR/kelowa (v$VERSION). $MSG_NO_ROOT"
case ":$PATH:" in *":$BIN_DIR:"*) ;; *) say "$MSG_PATH $BIN_DIR" ;; esac
