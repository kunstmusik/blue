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
