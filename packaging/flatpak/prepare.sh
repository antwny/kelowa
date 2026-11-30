#!/bin/sh
# Prepare the local build context with all Rust sources outside the build sandbox.
set -eu
cd "$(dirname "$0")/../.."
packaging/source-archive.sh
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)
ctx=target/flatpak-input
mkdir -p "$ctx"
cp "target/packages/kelowa-$version.tar.gz" "$ctx/kelowa.tar.gz"
cp packaging/flatpak/io.github.antwny.Kelowa.json "$ctx/"
cargo vendor --locked --versioned-dirs "$ctx/vendor" > "$ctx/config.generated"
sed "s|$ctx/vendor|vendor|g" "$ctx/config.generated" > "$ctx/cargo-vendor.toml"
