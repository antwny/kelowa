#!/usr/bin/env bash
# Exercise only packages built here, never execute third-party payloads.
set -euo pipefail
kelowa=$(realpath "${1:?pass a Kelowa binary or AppImage}")
test "$(id -u)" != 0 || { echo "Run without root" >&2; exit 1; }
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"
export APPIMAGE_EXTRACT_AND_RUN=1 KELOWA_DATA_HOME="$work/data"
export HOMEBREW_PREFIX="$work/brew"
lib="$HOMEBREW_PREFIX/opt/demo/lib"
mkdir -p "$lib" files/usr/{bin,share/{applications,pixmaps}}
echo 'int answer(void) {return 42;}' | cc -x c - -shared -fPIC -Wl,-soname,libkelowatest.so.1 -o "$lib/libkelowatest.so.1"
cc -o files/usr/bin/demo -x c - -L"$lib" -l:libkelowatest.so.1 <<'C'
#include <stdio.h>
extern int answer(void);
int main(int argc, char **argv) {
    if (argc != 2 || answer() != 42) return 1;
    puts(argv[1]);
    return 0;
}
C
printf '[Desktop Entry]\nType=Application\nName=Claude\nExec=demo %%U\nIcon=demo\nMimeType=x-scheme-handler/claude;\n' >files/usr/share/applications/demo.desktop
echo '<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"/>' >files/usr/share/pixmaps/demo.svg
mkdir -p package/DEBIAN
cp -r files/usr package/
cat > package/DEBIAN/control <<EOF
Package: kelowatest
Version: 1.0
Architecture: $(dpkg --print-architecture)
Maintainer: Test <test@example.org>
Description: Kelowa test
EOF
printf '#!/bin/sh\ntouch "%s/unexpected"\n' "$work" >package/DEBIAN/postinst
chmod 755 package/DEBIAN/postinst
chmod 755 package/DEBIAN
dpkg-deb --build package demo-deb.deb
cat >demo.spec <<EOF
Name: kelowatest
Version: 1.0
Release: 1
Summary: Kelowa test
License: MIT
AutoReqProv: no
%description
Test
%install
mkdir -p %{buildroot}
cp -r "$work/files/usr" %{buildroot}/
%post
touch "$work/unexpected"
%files
/usr/bin/demo
/usr/share/applications/demo.desktop
/usr/share/pixmaps/demo.svg
EOF
rpmbuild --define "_topdir $work/rpmbuild" -bb demo.spec
cp rpmbuild/RPMS/*/*.rpm demo-rpm.rpm
if HOMEBREW_PREFIX="$work/empty" "$kelowa" --convert-appimage demo-deb.deb; then
    echo 'Missing dependency accepted' >&2
    exit 1
fi
cp demo-deb.deb collision.deb
cp demo-rpm.rpm collision.rpm
cp demo-deb.deb upper.DEB
for pkg in demo-deb.deb demo-rpm.rpm collision.deb collision.rpm upper.DEB; do
    image=$("$kelowa" --convert-appimage "$work/$pkg")
    ext=${pkg##*.}
    test "$(basename "$image")" = "${pkg%.*}-${ext,,}-$(uname -m).AppImage"
    test -x "$image"
    test ! -e "$work/unexpected"
    test "$("$image" 'argument with spaces')" = 'argument with spaces'
    callback='claude://example.invalid/callback?code=test%20only&state=a%2Bb'
    test "$("$image" "$callback")" = "$callback"
    if "$kelowa" --convert-appimage "$work/$pkg"; then
        echo 'Overwrote an existing AppImage' >&2
        exit 1
    fi
    echo "OK: $pkg -> $(basename "$image")"
done
