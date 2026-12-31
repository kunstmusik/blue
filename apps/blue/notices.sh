#!/bin/sh
# Local GPUI bundle. Keep the exact source and bundle names together.
set -eu
case "${1:-}" in
    stage|check) ;;
    *) echo "Usage: sh notices.sh stage|check <licenses-directory>" >&2; exit 2 ;;
esac
dest=${2:?Missing bundle licenses directory}
root=$(CDPATH= cd "$(dirname "$0")/../.." && pwd)
if [ "$1" = stage ]; then mkdir -p "$dest/LICENSES"; fi

notice() {
    source_file=$root/$1
    bundled=$dest/$2
    if [ "$mode" = stage ]; then
        cp "$source_file" "$bundled.new"
        mv -f "$bundled.new" "$bundled"
    fi
    if [ ! -s "$source_file" ] || [ -L "$bundled" ] || ! cmp -s "$source_file" "$bundled"; then
        echo "Missing or changed notice: $bundled" >&2
        exit 1
    fi
}
mode=$1
notice LICENSE GPL-3.0.txt
notice THIRD_PARTY_NOTICES.md Blue-THIRD-PARTY-NOTICES.md
notice LICENSES/Apache-2.0.txt Apache-2.0.txt
notice LICENSES/MPL-2.0.txt MPL-2.0.txt
notice LICENSES/libsodium-ISC.txt libsodium-ISC.txt
notice LICENSES/BSL-1.0.txt BSL-1.0.txt
notice LICENSES/LGPL-2.1-or-later.txt LGPL-2.1-or-later.txt
notice apps/blue/packaging/Cargo-MIT.txt Cargo-MIT.txt
notice apps/blue/assets/objc2-MIT.txt objc2-MIT.txt
notice apps/blue/assets/fonts/NOTICE.txt Roboto-NOTICE.txt
notice apps/blue/assets/fonts/Roboto-SemiBold-OFL.txt Roboto-SemiBold-OFL.txt
notice apps/blue/assets/LICENSE-LUCIDE LICENSE-LUCIDE
notice apps/blue/assets/csound-opcodes-NOTICE.txt Csound-opcodes-NOTICE.txt
notice apps/blue/assets/tree-sitter-MIT.txt tree-sitter-MIT.txt
notice apps/blue/assets/tree-sitter-csound-MIT.txt tree-sitter-csound-MIT.txt
notice apps/blue/assets/tree-sitter-javascript-MIT.txt tree-sitter-javascript-MIT.txt
notice apps/blue/assets/tree-sitter-python-MIT.txt tree-sitter-python-MIT.txt
notice rust/LICENSE-blue-data-MIT Blue-data-MIT.txt
notice rust/licenses/roxmltree-MIT.txt roxmltree-MIT.txt
notice rust/licenses/ego-tree-ISC.txt ego-tree-ISC.txt
notice rust/licenses/foldhash-Zlib.txt foldhash-Zlib.txt
notice rust/licenses/same-file-MIT.txt same-file-MIT.txt
notice rust/licenses/rfd-MIT.txt rfd-MIT.txt
notice rust/licenses/rquickjs-MIT.txt rquickjs-MIT.txt
notice rust/licenses/quickjs-ng-MIT.txt quickjs-ng-MIT.txt
notice rust/licenses/code-repository.txt code-repository.txt
notice rust/licenses/unified-library.txt unified-library.txt
notice rust/licenses/blue-share.txt blue-share.txt
notice rust/licenses/local-control.txt local-control.txt
notice rust/licenses/physical-midi-MIT.txt physical-midi-MIT.txt
notice rust/licenses/ryu-js-BOOST.txt ryu-js-BOOST.txt
# Keep the relative license link in the unmodified BlueX7 attribution usable.
notice rust/crates/blue-data/resources/blue-x7-modern/LICENSES/Apache-2.0.txt LICENSES/Apache-2.0.txt
notice rust/crates/blue-data/resources/blue-x7-modern/ATTRIBUTION.md BlueX7-ATTRIBUTION.md
notice rust/crates/blue-data/resources/blue-x7-modern/provenance.json BlueX7-provenance.json
notice native/blue-engine/LICENSE.txt Blue-Engine-MIT.txt
notice native/blue-engine/THIRD_PARTY_NOTICES.md Blue-Engine-THIRD-PARTY-NOTICES.md
notice examples/THIRD_PARTY_NOTICES.md Examples-THIRD-PARTY-NOTICES.md
