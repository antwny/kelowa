#!/bin/sh
# Create local source inputs for makepkg and rpmbuild.
set -eu
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)
dir=target/packages
base=kelowa-$version
mkdir -p "$dir"
tar --sort=name --owner=0 --group=0 --numeric-owner --mtime="@${SOURCE_DATE_EPOCH:-0}" \
    --transform "s,^,$base/," -czf "$dir/$base.tar.gz" \
    Cargo.toml Cargo.lock Makefile LICENSE README.md crates assets packaging docs
digest=$(sha256sum "$dir/$base.tar.gz" | cut -d ' ' -f1)
sed -e "s/@VERSION@/$version/g" -e "s/@SHA256@/$digest/g" packaging/arch/PKGBUILD.in > "$dir/PKGBUILD"
sed "s/@VERSION@/$version/g" packaging/rpm/kelowa.spec.in > "$dir/kelowa.spec"
