#!/usr/bin/env bash
# Build host-native installers from an already validated, self-contained payload.
set -euo pipefail
export LC_ALL=C

fail() {
    echo "Blue installer: $*" >&2
    exit 1
}
[[ $# == 5 ]] || fail "expected target, absolute payload and empty output directories, version and suffix"
target=$1
version=$4
suffix=$5
case "$target" in
    macos-arm64|linux-x64|windows-x64) ;;
    *) fail "unknown target $target" ;;
esac

# shellcheck source=identity.sh
source "$(dirname "$0")/identity.sh"
installer_identity "$suffix"
name=blue-$target-$build

here=$(cd "$(dirname "$0")" && pwd -P)
directory() {
    local path=$1
    if [[ $target == windows-x64 ]]; then path=$(cygpath -u "$path") || exit 1; fi
    [[ $path == /* && -d $path && ! -L $path ]] || fail "expected absolute directory: $path"
    cd "$path" && pwd -P
}
payload=$(directory "$2")
out=$(directory "$3")
[[ $payload != / && $out != / && $out/ != "$payload/"* && $payload/ != "$out/"* ]] ||
    fail "use separate payload and output directories"
contents=$(find "$out" -mindepth 1 -print -quit)
[[ -z $contents ]] || fail "output directory must be empty"
special=$(find "$payload" ! -type d ! -type f -print -quit)
[[ -z $special ]] || fail "unexpected link or special file: $special"

bin=$payload
resources=$payload
extension=
case "$target" in
    macos-arm64)
        bin=$payload/Blue.app/Contents/MacOS
        resources=$payload/Blue.app/Contents/Resources ;;
    windows-x64) extension=.exe ;;
esac
for executable in "$bin/Blue$extension" "$bin/blue-engine$extension"; do
    [[ -f $executable && -s $executable && -x $executable ]] || fail "missing executable: $executable"
done
printf '%s\n' "$version" | cmp - "$resources/blue-version.txt" || fail "wrong payload version"
sh "$here/../notices.sh" check "$resources/licenses"

if [[ $track == beta ]]; then
    python=python3
    if [[ $target == windows-x64 ]]; then python=python; fi
    "$python" "$here/cargo-notices.py" check "$target" "$resources/licenses"
    cmp "$here/../../../docs/site/quarto-1.10.18-NOTICES.md" "$resources/manual/QUARTO-NOTICES.md"
fi

work=$(mktemp -d "$out/.installers.XXXXXXXX")
mounted=
cleanup() {
    # Never recursively clean up beneath an image that failed to detach.
    if [[ -n $mounted ]]; then hdiutil detach "$mounted" || return 1; fi
    rm -rf "$work"
}
trap cleanup EXIT

macos() {
    mkdir "$work/image" "$work/mount"
    ditto "$payload/Blue.app" "$work/image/$bundle_name.app"
    ln -s /Applications "$work/image/Applications"
    hdiutil create -volname "$product" -srcfolder "$work/image" -format UDZO "$work/test.dmg"
    hdiutil verify "$work/test.dmg"
    hdiutil attach -readonly -nobrowse -mountpoint "$work/mount" "$work/test.dmg"
    mounted=$work/mount
    [[ $(readlink "$mounted/Applications") == /Applications ]] || fail "missing Applications link"
    codesign --verify --deep --strict "$mounted/$bundle_name.app"
    diff -qr "$payload/Blue.app" "$mounted/$bundle_name.app"
    python3 "$here/verify-installed.py" "$mounted/$bundle_name.app/Contents/MacOS/Blue" "$version"
    hdiutil detach "$mounted"
    mounted=
    mv "$work/test.dmg" "$out/$name.dmg"
}

windows() {
    [[ -s $payload/libzmq.dll ]] || fail "missing libzmq.dll"
    [[ ! -e $payload/blue.ico ]] || fail "reserved filename blue.ico"
    cp -R "$payload" "$work/payload"
    cp "$here/windows.nsi" "$here/../assets/blue.ico" "$work/"
    cp "$work/blue.ico" "$work/payload/blue.ico"
    (
        cd "$work"
        defines=("-DBUILD=$build")
        if [[ $track == beta ]]; then
            [[ ! -e payload/Uninstall.exe ]] || fail "reserved uninstaller filename"
            defines+=("-DBETA=$beta")
            # Generate literal names at build time. Never trust a mutable
            # manifest during uninstall or recursively delete an install tree.
            python - <<'MANIFEST'
from pathlib import Path, PureWindowsPath

root = Path("payload")
files, folders, checks = [], [], []
for item in sorted(root.rglob("*"), reverse=True):
    relative = str(PureWindowsPath(item.relative_to(root)))
    if any(c in relative for c in '"$*?\r\n'):
        raise SystemExit("Unsupported NSIS filename: " + relative)
    if item.is_dir():
        folders.append(f'RMDir "$INSTDIR\\{relative}"\n')
        checks.append(f'StrCpy $1 "$INSTDIR\\{relative}"\nCall un.CheckDirectory\n')
    else:
        files.append(f'Delete "$INSTDIR\\{relative}"\n')
Path("check-directories.nsh").write_text("".join(reversed(checks)), encoding="utf-8-sig")
Path("remove-files.nsh").write_text("".join(files), encoding="utf-8-sig")
Path("remove-directories.nsh").write_text("".join(folders), encoding="utf-8-sig")
MANIFEST
        fi
        LC_ALL=C.UTF-8 makensis -V2 "${defines[@]}" windows.nsi
        7z x -y -overified installer.exe
        # Depending on 7-Zip's NSIS reader, the root may be named explicitly.
        root=verified
        # shellcheck disable=SC2016
        if [[ -d 'verified/$INSTDIR' ]]; then root='verified/$INSTDIR'; fi
        # 7-Zip skips empty directories. Compare each staged file by path
        # without requiring NSIS metadata to match an unpacked directory.
        find payload -type f -print0 > files
        while IFS= read -r -d '' file; do
            cmp "$file" "$root/${file#payload/}"
        done < files
        # Only use a disposable hosted runner profile. Leave its files in place
        # for VM teardown and refuse to touch an existing installation.
        if [[ ${GITHUB_ACTIONS:-} == true ]]; then
            [[ ${BLUE_RUNNER_ENVIRONMENT:-} == github-hosted ]] || fail "requires a fresh hosted runner"
            pwsh -NoProfile -NonInteractive -File "$here/verify-windows.ps1" "$build" "$product"
            installed="$(cygpath -u "$LOCALAPPDATA")/Programs/$product/$build"
            if [[ $track == beta ]]; then
                [[ -s $installed/Uninstall.exe ]] || fail "missing beta uninstaller"
                diff -qr -x Uninstall.exe payload "$installed"
            else
                diff -qr payload "$installed"
            fi
            python "$here/verify-installed.py" "$installed/Blue.exe" "$version"
        fi
    )
    mv "$work/installer.exe" "$out/$name.exe"
}

desktop() {
    cat > "$1/$package.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=$product
Exec=$2
Icon=$package
Terminal=false
Categories=AudioVideo;Audio;Music;
DESKTOP
    desktop-file-validate "$1/$package.desktop"
}

linux() {
    [[ -s $payload/libzmq.so.5 ]] || fail "missing libzmq.so.5"
    [[ ${APPIMAGE_RUNTIME:-} == /* && -s $APPIMAGE_RUNTIME ]] || fail "set APPIMAGE_RUNTIME to the pinned runtime"
    local deb=$work/deb app=$work/AppDir icons=usr/share/icons/hicolor/512x512/apps
    mkdir -p "$deb/DEBIAN" "$deb/opt" "$deb/usr/share/applications" "$deb/$icons"
    cp -a "$payload" "$deb/opt/$package"
    chmod 755 "$deb/opt/$package"
    desktop "$deb/usr/share/applications" "/opt/$package/Blue"
    cp "$here/../assets/blueIcon.png" "$deb/$icons/$package.png"
    cat > "$deb/DEBIAN/control" <<CONTROL
Package: $package
Version: $debian_version
Architecture: amd64
Maintainer: Steven Yi <stevenyi@gmail.com>
Section: sound
Priority: optional
Depends: libasound2t64 | libasound2, libc6, libgcc-s1, libstdc++6, libfontconfig1, libwayland-client0, libxcb1, libxkbcommon0, libxkbcommon-x11-0
Description: $description
CONTROL
    dpkg-deb --build --root-owner-group "$deb" "$work/test.deb"
    [[ $(dpkg-deb -f "$work/test.deb" Package) == "$package" &&
        $(dpkg-deb -f "$work/test.deb" Version) == "$debian_version" ]] || fail "wrong Debian identity"
    dpkg-deb --extract "$work/test.deb" "$work/extracted"
    diff -qr "$payload" "$work/extracted/opt/$package"
    python3 "$here/verify-installed.py" "$work/extracted/opt/$package/Blue" "$version"

    mkdir "$app"
    cp -a "$payload" "$app/$package"
    desktop "$app" AppRun
    cp "$deb/$icons/$package.png" "$app/"
    cat > "$app/AppRun" <<'RUN'
#!/bin/sh
# Keep runtime extraction separate from the installed application's
# disposable profile. Never change normal launch settings.
if [ "${BLUE_CHECK_APPIMAGE:-}" = 1 ]; then
    case "${1:-}" in
        --blue-package-probe|--blue-package-verify-metadata|--blue-package-verify-project|--blue-package-verify-mismatch)
            export TMPDIR="$HOME" XDG_RUNTIME_DIR="$HOME"
            unset BLUE_CHECK_APPIMAGE
            ;;
    esac
fi
exec "$(dirname "$0")/blue-test/Blue" "$@"
RUN
    if [[ $track == beta ]]; then sed -i 's|/blue-test/Blue|/blue-beta/Blue|' "$app/AppRun"; fi
    chmod 755 "$app/AppRun"
    ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "${APPIMAGETOOL:-appimagetool}" \
        --runtime-file "$APPIMAGE_RUNTIME" "$app" "$work/test.AppImage"
    (cd "$work" && ./test.AppImage --appimage-extract >/dev/null)
    diff -qr "$payload" "$work/squashfs-root/$package"
    test -x "$work/squashfs-root/AppRun"
    python3 "$here/verify-installed.py" "$work/test.AppImage" "$version"
    python3 "$here/verify-installed.py" "$work/squashfs-root/AppRun" "$version"
    mv "$work/test.deb" "$out/$name.deb"
    mv "$work/test.AppImage" "$out/$name.AppImage"
}

case "$target" in
    macos-arm64) macos ;;
    windows-x64) windows ;;
    linux-x64) linux ;;
esac
