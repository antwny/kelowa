#!/bin/sh
# Build from a native binary after running make build.
set -eu
cd "$(dirname "$0")/.."
binary=$(realpath "${1:-target/release/kelowa}")
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
arch=$(dpkg --print-architecture)
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)
make install DESTDIR="$stage/root" PREFIX=/usr BINARY="$binary"
strip --strip-unneeded "$stage/root/usr/bin/kelowa"
mkdir -p "$stage/root/DEBIAN" "$stage/debian" target/packages
touch "$stage/debian/control"
deps=$(cd "$stage" && dpkg-shlibdeps -O -e"root/usr/bin/kelowa")
cat >"$stage/root/DEBIAN/control" <<CONTROL
Package: kelowa
Version: $version
Section: admin
Priority: optional
Architecture: $arch
Maintainer: Kelowa Store contributors
Depends: ${deps#shlibs:Depends=}, libvulkan1
Recommends: flatpak, squashfs-tools, libarchive-tools, binutils, libgtk-3-bin, pkexec
Description: Native desktop software catalog and package manager
 Browse applications from Flathub and GitHub Releases.
CONTROL
dpkg-deb --root-owner-group -Zxz --build "$stage/root" "target/packages/kelowa_${version}_${arch}.deb"
