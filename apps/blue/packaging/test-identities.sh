#!/usr/bin/env bash
# No installer or system profile is touched.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd -P)
current=$(awk -F '"' '/^version = / {print $2; exit}' "$here/../Cargo.toml")
fail() { echo "$*" >&2; exit 1; }
identity() (
    version=$1
    if [[ $# == 3 ]]; then BLUE_PACKAGE_TRACK=$3; else unset BLUE_PACKAGE_TRACK; fi
    # shellcheck source=identity.sh
    source "$here/identity.sh"
    installer_identity "$2"
    echo "$product|$build|$package|$debian_version|$bundle_id|$bundle_name|$bundle_version"
)
reject() {
    if identity "$@" 2>/dev/null; then fail "accepted unexpected package identity $*"; fi
}
[[ $(identity 1.2.3 123456789abc) == \
    'Blue Test|1.2.3-123456789abc|blue-test|1.2.3-123456789abc|com.kunstmusik.blue.gpui|Blue|1.2.3' ]]
pr=$current-pr12-123456789abc
[[ $(identity "$current" pr12-123456789abc test) == \
    "Blue Test|$pr|blue-test|$pr|com.kunstmusik.blue.gpui|Blue|3.0.0" ]]
n=${current##*.}
[[ $(identity "$current" release beta) == \
    "Blue Beta|$current|blue-beta|3.0.0~beta.$n|com.kunstmusik.blue.beta|Blue Beta|3.0.0b$n" ]]
reject "$current" release
reject "$current" release test
reject "$current" 123456789abc beta
reject "$current" pr12-123456789abc beta
reject "$current" release stable
reject "$current" release ''
reject "$current" '../other'
reject 3.0.0 release beta
reject 3.0.0-beta.0 release beta
reject 3.0.0-beta.256 release beta
reject "3.0.0-beta.$((n + 1))" release beta
reject "$current+unapproved" release beta
reject "3.0.0-beta.0$n" release beta
if command -v dpkg >/dev/null; then
    dpkg --compare-versions "3.0.0~beta.$n" lt "3.0.0~beta.$((n + 1))"
    dpkg --compare-versions "3.0.0~beta.$n" lt 3.0.0
fi
echo "Installer identities verified for $current"
