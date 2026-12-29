#!/bin/sh
# Stage the reviewed factory catalog and its notice before replacing the old copy.
set -eu
test "$#" = 2
asset_list="$(dirname "$0")/assets/examples.txt"
source_root=$1
resources=$2
mkdir -p "$resources"
staging=$(mktemp -d "$resources/.examples.XXXXXX")
cleanup() {
    if [ -e "$staging/previous" ] || [ -L "$staging/previous" ]; then
        echo "The previous example bundle is available in $staging/previous." >&2
    else
        rm -rf "$staging"
    fi
}
trap cleanup EXIT
mkdir "$staging/content"
while IFS= read -r item || [ -n "$item" ]; do
    if [ ! -f "$source_root/$item" ] || [ -L "$source_root/$item" ]; then
        echo "Missing regular factory asset $source_root/$item." >&2
        exit 1
    fi
    mkdir -p "$staging/content/$(dirname "$item")"
    cp "$source_root/$item" "$staging/content/$item"
done < "$asset_list"
if [ ! -f "$source_root/THIRD_PARTY_NOTICES.md" ] || [ -L "$source_root/THIRD_PARTY_NOTICES.md" ]; then
    echo "Missing regular factory notice $source_root/THIRD_PARTY_NOTICES.md." >&2
    exit 1
fi
cp "$source_root/THIRD_PARTY_NOTICES.md" "$staging/content/THIRD_PARTY_NOTICES.md"
if [ -e "$resources/examples" ] || [ -L "$resources/examples" ]; then
    mv "$resources/examples" "$staging/previous"
fi
if ! mv "$staging/content" "$resources/examples"; then
    if [ -e "$staging/previous" ] || [ -L "$staging/previous" ]; then
        mv "$staging/previous" "$resources/examples"
    fi
    exit 1
fi
rm -rf "$staging/previous"
