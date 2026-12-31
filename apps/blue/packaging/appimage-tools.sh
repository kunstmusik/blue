#!/usr/bin/env bash
# Fetch specific build inputs, never execute unverified rolling releases.
set -euo pipefail
work=$(mktemp -d "${RUNNER_TEMP:?}/blue-appimage.XXXXXXXX")
fetch() {
    echo "Fetching $1"
    # Avoid the runner's shared anonymous API quota. Limit credentials to
    # the GitHub API request, never the raw license or redirected assets.
    local -a args=(--fail --location --silent --show-error --retry 3 --proto '=https'
        -H 'Accept: application/octet-stream')
    if [[ "$1" == https://api.github.com/repos/AppImage/* && -n ${GH_TOKEN:-} ]]; then
        printf 'Authorization: Bearer %s\n' "$GH_TOKEN" | curl "${args[@]}" -H @- "$1" -o "$2"
    else
        curl "${args[@]}" "$1" -o "$2"
    fi
    printf '%s  %s\n' "$3" "$2" | sha256sum --check
}
fetch https://api.github.com/repos/AppImage/appimagetool/releases/assets/715388534 \
    "$work/appimagetool" e8c1169c4af66c3184d7ee110713d4be04befe671fa358e2c1591ee840553b03
fetch https://api.github.com/repos/AppImage/type2-runtime/releases/assets/657374641 \
    "$work/runtime" 617aa77314d57c8b8e4fae9c3f0b35af7b30d5529cb69e98f64f92510ed98a46
fetch https://raw.githubusercontent.com/AppImage/type2-runtime/fedfad51acc2860b2916a1eef32ba4a500ff31ef/LICENSE \
    dist/payload/licenses/AppImage-runtime.txt aa154fc9070614bbe7921f89db11efd1dba7a1f3a41685958110e2230f9c0ca1
chmod +x "$work/appimagetool"
printf 'APPIMAGETOOL=%s\nAPPIMAGE_RUNTIME=%s\n' "$work/appimagetool" "$work/runtime" >> "${GITHUB_ENV:?}"

# The public image embeds an independent statically linked runtime. Keep
# its source and patched libfuse build recipe with the shipped binary.
if [[ ${BLUE_PACKAGE_TRACK:-test} == beta ]]; then
    dest=dist/payload/licenses/AppImage
    mkdir "$dest"
    fetch https://codeload.github.com/AppImage/type2-runtime/tar.gz/fedfad51acc2860b2916a1eef32ba4a500ff31ef \
        "$dest/runtime.tar.gz" e27ea3c837e9c660e1a9a2993b673ae93bbb53077330efba8654031e302d4e8e
    fetch https://github.com/libfuse/libfuse/releases/download/fuse-3.15.0/fuse-3.15.0.tar.xz \
        "$dest/fuse-3.15.0.tar.xz" 70589cfd5e1cff7ccd6ac91c86c01be340b227285c5e200baa284e401eea2ca0
    fetch https://codeload.github.com/vasi/squashfuse/tar.gz/0.5.2 \
        "$dest/squashfuse-0.5.2.tar.gz" db0238c5981dabbd80ee09ae15387f390091668ca060a7bc38047912491443d3
    tar -xOf "$dest/fuse-3.15.0.tar.xz" fuse-3.15.0/LGPL2.txt > "$dest/LGPL2.txt"
    tar -xOf "$dest/squashfuse-0.5.2.tar.gz" squashfuse-0.5.2/LICENSE > "$dest/squashfuse.txt"
    fetch https://musl.libc.org/releases/musl-1.2.5.tar.gz \
        "$work/musl.tar.gz" a9a118bbe84d8764da0ea0d28b3ab3fae8477fc7e4085d90102b8596fc7c75e4
    tar -xOf "$work/musl.tar.gz" musl-1.2.5/COPYRIGHT > "$dest/musl.txt"
    fetch https://raw.githubusercontent.com/facebook/zstd/v1.5.6/LICENSE \
        "$dest/zstd.txt" 7055266497633c9025b777c78eb7235af13922117480ed5c674677adc381c9d8
    fetch https://raw.githubusercontent.com/madler/zlib/v1.3.2/LICENSE \
        "$dest/zlib.txt" e32ff4e00d9d94930537635291da39e7e612703334bf6fde8c7f1686fe8a45a2
    fetch https://raw.githubusercontent.com/microsoft/mimalloc/v2.1.7/LICENSE \
        "$dest/mimalloc.txt" 19c99805e7a44a34b297a75d1edea9985e300066dfc024d5c99d4236d4573b5d
    cp "$(dirname "$0")/runtime-sources.md" "$dest/README.md"
    for file in "$dest"/*; do test -s "$file"; done
fi
