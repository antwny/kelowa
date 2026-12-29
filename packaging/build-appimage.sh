#!/usr/bin/env bash
# Build a release AppImage of Kelowa Store from an already compiled binary.
#
# Usage:
#   cargo build --locked --release -p kelowa-app
#   packaging/build-appimage.sh [BINARY]
#
# Environment:
#   OUT_DIR            Output directory (default: <repo>/dist)
#   APPIMAGETOOL       appimagetool executable (default: appimagetool on PATH)
#   RUNTIME_FILE       Optional type-2 runtime passed to appimagetool --runtime-file
#   SOURCE_DATE_EPOCH  Timestamp used for the SquashFS image (defaults to the
#                      last git commit time, or 0 when there is no git history)
#   TMPDIR             Directory used for the temporary AppDir
#
# The resulting files are:
#   $OUT_DIR/Kelowa-<version>-<host-arch>.AppImage
#   $OUT_DIR/Kelowa-<version>-<host-arch>.AppImage.sha256
set -euo pipefail

APP_ID="io.github.antwny.Kelowa"
ROOT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)"
OUT_DIR="${OUT_DIR:-$ROOT_DIR/dist}"
APPIMAGETOOL="${APPIMAGETOOL:-appimagetool}"

die() {
    printf 'build-appimage: error: %s\n' "$*" >&2
    exit 1
}

need() {
    command -v "$1" >/dev/null 2>&1 || die "required tool not found: $1"
}

if [ "${1:-}" = "-h" ] || [ "${1:-}" = "--help" ]; then
    sed -n '2,14p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
    exit 0
fi

# Resolve the binary before changing directory so relative arguments are
# interpreted from the caller's working directory.
binary_arg="${1:-$ROOT_DIR/target/release/kelowa}"
[ -e "$binary_arg" ] || die "binary not found: $binary_arg (run: cargo build --locked --release -p kelowa-app)"
binary="$(realpath -e -- "$binary_arg")"
[ -x "$binary" ] || die "binary is not executable: $binary"

cd "$ROOT_DIR"
for tool in make install realpath mktemp readlink dirname sed chmod sha256sum file rsvg-convert; do
    need "$tool"
done

for file in \
    "packaging/$APP_ID.desktop" \
    "packaging/$APP_ID.metainfo.xml" \
    "assets/icons/$APP_ID.svg"; do
    [ -f "$file" ] || die "missing packaging input: $file"
done

# appimagetool is itself distributed as an AppImage. When FUSE is unavailable
# it can extract itself and run, so retry that way instead of failing.
if ! "$APPIMAGETOOL" --version >/dev/null 2>&1; then
    if APPIMAGE_EXTRACT_AND_RUN=1 "$APPIMAGETOOL" --version >/dev/null 2>&1; then
        export APPIMAGE_EXTRACT_AND_RUN=1
    else
        die "appimagetool is not runnable: $APPIMAGETOOL (install appimagetool or set APPIMAGETOOL=/path/to/appimagetool)"
    fi
fi

case "$(uname -m)" in
    x86_64)
        host_arch=x86_64
        appimage_arch=x86_64
        expected_file="ELF 64-bit.*x86-64"
        ;;
    aarch64 | arm64)
        host_arch=aarch64
        appimage_arch=arm_aarch64
        expected_file="ELF 64-bit.*ARM aarch64"
        ;;
    *)
        die "unsupported build architecture: $(uname -m) (supported: x86_64, aarch64)"
        ;;
esac

file -b -- "$binary" | grep -Eq "$expected_file" \
    || die "binary is not a 64-bit $host_arch ELF executable: $(file -b -- "$binary")"

if command -v ldd >/dev/null 2>&1; then
    missing_libraries="$(ldd "$binary" 2>&1 | grep 'not found' || true)"
    [ -z "$missing_libraries" ] || die "binary has unresolved shared libraries:
$missing_libraries"
fi

version="$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)"
[ -n "$version" ] || die "could not read the workspace version from Cargo.toml"
reported_version="$("$binary" --version)" || die "binary failed to run on this host: $binary"
[ "$reported_version" = "Kelowa $version" ] \
    || die "binary reports '$reported_version' but Cargo.toml declares $version"

stage="$(mktemp -d "${TMPDIR:-/tmp}/kelowa-appimage.XXXXXX")"
trap 'rm -rf -- "$stage"' EXIT
appdir="$stage/Kelowa.AppDir"
mkdir -p -- "$appdir"

# Installs the binary, desktop entry, icon, metainfo, MIME package and license
# into $appdir/usr following the same layout as the system packages.
make install DESTDIR="$appdir" PREFIX=/usr BINARY="$binary"

cat >"$appdir/AppRun" <<'APPRUN'
#!/bin/sh
# AppRun for Kelowa Store. The AppImage runtime exports APPDIR and adds
# $APPDIR/usr/bin to PATH. When the AppDir is run directly (for example after
# --appimage-extract), resolve the directory from this script's real path.
set -eu
if [ -z "${APPDIR:-}" ] || [ ! -x "${APPDIR}/usr/bin/kelowa" ]; then
    self="$0"
    if command -v readlink >/dev/null 2>&1; then
        resolved="$(readlink -f -- "$self" 2>/dev/null || true)"
        if [ -n "$resolved" ]; then
            self="$resolved"
        fi
    fi
    APPDIR="$(CDPATH= cd -- "$(dirname -- "$self")" && pwd -P)"
    export APPDIR
fi
exec "$APPDIR/usr/bin/kelowa" "$@"
APPRUN
chmod 0755 "$appdir/AppRun"

# appimagetool expects the desktop entry and icon at the AppDir root, named
# after the desktop id and its Icon= value. Copies (not symlinks) keep the
# archive friendly to integration tools that read these files directly.
install -m 0644 -- "$appdir/usr/share/applications/$APP_ID.desktop" "$appdir/$APP_ID.desktop"
rsvg-convert -w 256 -h 256 -o "$appdir/$APP_ID.png" "assets/icons/$APP_ID.svg"
install -m 0644 "$appdir/$APP_ID.png" "$appdir/.DirIcon"
install -m 0644 assets/third_party/sonora-inter/LICENSE.txt "$appdir/usr/share/licenses/kelowa/Inter.txt"
install -m 0644 assets/third_party/sonora-lucide/LICENSE "$appdir/usr/share/licenses/kelowa/Lucide.txt"
# TryExec=kelowa would hide the entry once an integration tool rewrites Exec to
# the AppImage path and 'kelowa' is not on PATH.
sed -i '/^TryExec=/d' "$appdir/$APP_ID.desktop"

if command -v desktop-file-validate >/dev/null 2>&1; then
    desktop-file-validate "$appdir/$APP_ID.desktop"
fi

# The AppDir is copied into SquashFS; make sure every file is world-readable
# and AppRun is executable for everyone regardless of the caller's umask.
chmod -R a+rX -- "$appdir"

mkdir -p -- "$OUT_DIR"
output="$OUT_DIR/Kelowa-$version-$host_arch.AppImage"

if [ -z "${SOURCE_DATE_EPOCH:-}" ]; then
    if git -C "$ROOT_DIR" rev-parse --git-dir >/dev/null 2>&1; then
        SOURCE_DATE_EPOCH="$(git -C "$ROOT_DIR" log -1 --pretty=%ct 2>/dev/null || true)"
    fi
    export SOURCE_DATE_EPOCH="${SOURCE_DATE_EPOCH:-0}"
fi

tool_args=(--no-appstream)
if [ -n "${RUNTIME_FILE:-}" ]; then
    [ -f "$RUNTIME_FILE" ] || die "RUNTIME_FILE does not exist: $RUNTIME_FILE"
    install -Dm644 "$RUNTIME_FILE" "$appdir/usr/lib/kelowa/runtime"
    tool_args+=(--runtime-file "$RUNTIME_FILE")
fi

# Metainfo is validated by the quality workflow; --no-appstream keeps this
# script independent of appstreamcli and of online AppStream checks.
ARCH="$appimage_arch" "$APPIMAGETOOL" "${tool_args[@]}" "$appdir" "$output"
chmod 0755 -- "$output"

(cd "$OUT_DIR" && sha256sum -- "$(basename -- "$output")" >"$(basename -- "$output").sha256")

# Smoke test: --appimage-extract-and-run works without FUSE and --version
# exits before the GPUI window is created.
smoke_output="$(APPIMAGE_EXTRACT_AND_RUN=1 "$output" --version 2>/dev/null || true)"
[ "$smoke_output" = "Kelowa $version" ] \
    || die "AppImage smoke test failed (expected 'Kelowa $version', got '${smoke_output:-no output}')"

printf 'Built %s\n' "$output"
printf 'SHA-256 %s\n' "$(cut -d ' ' -f1 "$output.sha256")"
