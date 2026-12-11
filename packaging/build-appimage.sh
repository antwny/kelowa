#!/bin/sh
# Use appimagetool from the build environment with a compatible target runtime.
set -eu
cd "$(dirname "$0")/.."
binary=$(realpath "${1:-target/release/kelowa}")
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
appdir="$stage/Kelowa.AppDir"
make install DESTDIR="$appdir" PREFIX=/usr BINARY="$binary"
cat >"$appdir/AppRun" <<'APP'
#!/bin/sh
exec "$(dirname "$0")/usr/bin/kelowa" "$@"
APP
chmod +x "$appdir/AppRun"
id=io.github.antwny.Kelowa
ln -s "usr/share/applications/$id.desktop" "$appdir/$id.desktop"
ln -s "usr/share/icons/hicolor/scalable/apps/$id.svg" "$appdir/$id.svg"
mkdir -p target/packages
arch=$(uname -m)
ARCH="$arch" appimagetool "$appdir" "target/packages/Kelowa-$arch.AppImage"
