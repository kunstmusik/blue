# Sourced by both staging and installer creation. Keep the default invocation
# for commit builds and require a deliberate opt-in for unsuffixed betas.
# shellcheck shell=bash
export LC_ALL=C
: "${version:?missing package version}"
track=${BLUE_PACKAGE_TRACK-test}
number='(0|[1-9][0-9]*)'
identifier="($number|[0-9]*[a-zA-Z-][a-zA-Z0-9-]*)"
semver="^$number\.$number\.$number(-$identifier(\.$identifier)*)?(\+[a-zA-Z0-9-]+(\.[a-zA-Z0-9-]+)*)?$"
[[ $version =~ $semver && ${#version} -le 64 ]] || fail "invalid version"
short=${version%%[-+]*}
bundle_version=$short
bundle_id=com.kunstmusik.blue.gpui
bundle_name=Blue
product='Blue Test'
package=blue-test
case "$track" in
    test) ;;
    beta)
        # Apple limits development suffixes to 1..255. Limit the base to
        # this release series pending review of stable and other channels.
        [[ $version =~ ^3\.0\.0-beta\.([1-9][0-9]{0,2})$ ]] || fail "expected 3.0.0-beta.N"
        beta=${BASH_REMATCH[1]}
        (( beta <= 255 )) || fail "beta number out of range"
        manifest=$(dirname "${BASH_SOURCE[0]}")/../Cargo.toml
        [[ $(awk -F '"' '/^version = / {print $2; exit}' "$manifest") == "$version" ]] ||
            fail "beta version does not match Cargo.toml"
        bundle_version=${short}b$beta
        bundle_id=com.kunstmusik.blue.beta
        product='Blue Beta'
        bundle_name=$product
        package=blue-beta
        ;;
    *) fail "unknown package track" ;;
esac

# The installer is the only step that accepts a commit or release marker.
installer_identity() {
    local suffix=$1
    if [[ $track == beta ]]; then
        [[ $suffix == release ]] || fail "expected release marker"
        build=$version
        debian_version=$short~beta.$beta
        description="Blue music composition environment (beta)"
    else
        [[ $suffix =~ ^(pr[1-9][0-9]{0,9}-)?[0-9a-f]{7,40}$ ]] || fail "invalid suffix"
        build=$version-$suffix
        debian_version=$build
        description="Blue music composition environment (test build)"
    fi
    # These outputs are read by installers.sh.
    # shellcheck disable=SC2034
    readonly build debian_version description
}
# The two packaging steps consume distinct subsets of these outputs.
# shellcheck disable=SC2034
readonly bundle_version bundle_id bundle_name product package
