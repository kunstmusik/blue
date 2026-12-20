#!/bin/sh
# Only stage the reviewed files. Check them all before publishing the helper.
set -eu
src=${1:?Missing library distribution}
dest=${2:?Missing libraries destination}
set -- licenses/bundled-dependencies.json \
    licenses/Blue-GPL-3.0-or-later.txt licenses/Blue-data-MIT.txt \
    licenses/LICENSES/Apache-2.0.txt \
    licenses/resources/blue-x7-modern/ATTRIBUTION.md \
    licenses/resources/blue-x7-modern/provenance.json \
    licenses/rgrove-parse-xml-ISC.txt licenses/saxes-ISC.txt licenses/xmlchars-MIT.txt \
    blue-libraries.cjs
for name do
    test -s "$src/$name" || { echo "Missing library file $name" >&2; exit 1; }
done
for name do
    mkdir -p "$dest/$(dirname "$name")"
    cp "$src/$name" "$dest/$name.new"
    cmp "$src/$name" "$dest/$name.new"
    mv -f "$dest/$name.new" "$dest/$name"
done
