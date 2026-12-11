#!/bin/sh
# The 0.3.0 self-updater accepts only these archive entries. Keep future
# releases within this list so installed 0.3.0 copies can update directly.
set -eu

archive=${1:?usage: check-updater-compat.sh ARCHIVE}
entries=$(tar -tzf "$archive")
found_binary=false
found_version=false
while IFS= read -r entry; do
    case "$entry" in
        kelowa) found_binary=true ;;
        VERSION) found_version=true ;;
        io.github.antwny.Kelowa.svg|io.github.antwny.Kelowa.desktop|io.github.antwny.Kelowa.metainfo.xml) ;;
        *) printf 'Entry rejected by the 0.3.0 updater: %s\n' "$entry" >&2; exit 1 ;;
    esac
done <<EOF
$entries
EOF

[ "$found_binary" = true ] && [ "$found_version" = true ] || {
    printf 'Release archive is missing kelowa or VERSION\n' >&2
    exit 1
}

tar -tvzf "$archive" | while IFS= read -r entry; do
    case "$entry" in
        -*) ;;
        *) printf 'Release archive contains a non-regular file\n' >&2; exit 1 ;;
    esac
done
