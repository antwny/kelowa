#!/bin/sh
set -eu

REPOSITORY="antwny/kelowa"
ARCHIVE="kelowa-linux-x86_64.tar.gz"
RELEASE_URL="https://github.com/$REPOSITORY/releases/latest/download"

say() { printf '%s\n' "Kelowa: $*"; }
fail() { say "error: $*" >&2; exit 1; }

if [ "${1:-}" = "--help" ] || [ "${1:-}" = "-h" ]; then
    cat <<'HELP'
Kelowa user installer (Linux x86_64)
Usage: curl -fsSL https://raw.githubusercontent.com/antwny/kelowa/main/install.sh | sh

Installs into ~/.local without root. The release archive is checked against its
SHA-256 file before extraction. Existing binaries are preserved as kelowa.previous.
HELP
    exit 0
fi
[ "$#" -eq 0 ] || fail "unknown installer argument: $1"
[ "$(uname -s)" = "Linux" ] || fail "Kelowa's native installer currently supports Linux only."
[ "$(uname -m)" = "x86_64" ] || fail "this release currently supports x86_64, not $(uname -m)."
[ "$(id -u)" -ne 0 ] || fail "run this installer as your desktop user, without sudo."
[ -n "${HOME:-}" ] || fail "HOME is not set."
command -v curl >/dev/null 2>&1 || fail "curl is required."
command -v tar >/dev/null 2>&1 || fail "tar is required."
command -v sha256sum >/dev/null 2>&1 || fail "sha256sum is required."
command -v ldd >/dev/null 2>&1 || fail "ldd is required to check GPUI runtime libraries."
command -v grep >/dev/null 2>&1 || fail "grep is required."

BIN_DIR=${XDG_BIN_HOME:-"$HOME/.local/bin"}
DATA_HOME=${XDG_DATA_HOME:-"$HOME/.local/share"}
case "$BIN_DIR" in /*) ;; *) fail "XDG_BIN_HOME must be an absolute path." ;; esac
case "$DATA_HOME" in /*) ;; *) fail "XDG_DATA_HOME must be an absolute path." ;; esac
case "$BIN_DIR/" in "$HOME"/*) ;; *) fail "the user binary directory must be inside HOME." ;; esac
mkdir -p "$BIN_DIR" "$DATA_HOME"
[ -w "$BIN_DIR" ] || fail "cannot write to $BIN_DIR."
[ -w "$DATA_HOME" ] || fail "cannot write to $DATA_HOME."

STAGE=$(mktemp -d "${TMPDIR:-/tmp}/kelowa-install.XXXXXX") || fail "cannot create a temporary directory."
cleanup() {
    rm -rf "$STAGE"
    rm -f "$BIN_DIR/.kelowa-new.$$" "$BIN_DIR/.kelowa-previous.$$"
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM

say "downloading the latest stable GitHub release…"
curl --fail --location --silent --show-error --retry 2 --connect-timeout 20 \
    --max-time 300 --max-filesize 262144000 "$RELEASE_URL/$ARCHIVE" -o "$STAGE/$ARCHIVE" \
    || fail "no stable release asset is available yet, or the download failed."
curl --fail --location --silent --show-error --retry 2 --connect-timeout 20 \
    --max-time 60 --max-filesize 32768 "$RELEASE_URL/$ARCHIVE.sha256" -o "$STAGE/$ARCHIVE.sha256" \
    || fail "the release checksum could not be downloaded."

EXPECTED=$(awk -v name="$ARCHIVE" '$2 == name || $2 == "*" name { print $1; found++ } END { if (found != 1) exit 1 }' "$STAGE/$ARCHIVE.sha256") \
    || fail "the release checksum file does not name the expected archive."
case "$EXPECTED" in
    *[!0123456789abcdefABCDEF]*|'') fail "the release checksum is malformed." ;;
esac
[ "${#EXPECTED}" -eq 64 ] || fail "the release checksum must be a SHA-256 digest."
(cd "$STAGE" && printf '%s  %s\n' "$EXPECTED" "$ARCHIVE" | sha256sum --check --status) \
    || fail "SHA-256 verification failed; the archive was discarded."

ENTRIES=$(tar -tzf "$STAGE/$ARCHIVE") || fail "the verified release archive cannot be read."
printf '%s\n' "$ENTRIES" | while IFS= read -r entry; do
    case "$entry" in
        kelowa|VERSION|io.github.antwny.Kelowa.svg|io.github.antwny.Kelowa.desktop|io.github.antwny.Kelowa.metainfo.xml) ;;
        *) say "error: unexpected archive member: $entry" >&2; exit 1 ;;
    esac
done || fail "the release archive contains an unexpected path."
tar -tvzf "$STAGE/$ARCHIVE" | while IFS= read -r line; do
    case "$line" in -*) ;; *) say "error: archive contains a link or special file." >&2; exit 1 ;; esac
done || fail "the release archive contains a non-regular file."

mkdir "$STAGE/unpacked"
tar -xzf "$STAGE/$ARCHIVE" -C "$STAGE/unpacked" --no-same-owner --no-same-permissions
[ -x "$STAGE/unpacked/kelowa" ] || fail "the release does not contain an executable Kelowa binary."
VERSION=$(cat "$STAGE/unpacked/VERSION")
case "$VERSION" in
    *[!0-9.]*|'') fail "the release VERSION file is invalid." ;;
esac
ldd "$STAGE/unpacked/kelowa" >"$STAGE/dependencies.txt" 2>&1 \
    || fail "the release binary is not a compatible Linux executable."
if grep -q 'not found' "$STAGE/dependencies.txt"; then
    cat "$STAGE/dependencies.txt" >&2
    fail "required GPUI graphics libraries are missing. See docs/INSTALL.md."
fi
"$STAGE/unpacked/kelowa" --version | grep -q "Kelowa $VERSION$" \
    || fail "the release binary failed its version startup check."

say "installing v$VERSION for this user…"
install -m 0755 "$STAGE/unpacked/kelowa" "$BIN_DIR/.kelowa-new.$$"
if [ -L "$BIN_DIR/kelowa" ]; then
    fail "$BIN_DIR/kelowa is a symlink; refusing to replace or back up its target."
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
install -Dm 0644 "$STAGE/unpacked/io.github.antwny.Kelowa.desktop" "$APP_DIR/io.github.antwny.Kelowa.desktop"
DESKTOP_BIN=$(printf '%s' "$BIN_DIR/kelowa" | sed 's/[\\&|]/\\&/g')
sed -i "s|^Exec=kelowa$|Exec=\"$DESKTOP_BIN\"|; s|^TryExec=kelowa$|TryExec=\"$DESKTOP_BIN\"|" \
    "$APP_DIR/io.github.antwny.Kelowa.desktop"
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$APP_DIR" >/dev/null 2>&1 || true
fi

say "installed at $BIN_DIR/kelowa (v$VERSION). No root access was used."
case ":$PATH:" in *":$BIN_DIR:"*) ;; *) say "add $BIN_DIR to PATH to run 'kelowa' from a terminal." ;; esac
