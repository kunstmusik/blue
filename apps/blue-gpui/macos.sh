#!/bin/sh
# Make a local, unsigned app for launching Blue from Finder.
set -eu
cd "$(dirname "$0")"
cargo build --locked
app="target/Blue GPUI.app/Contents"
mkdir -p "$app/MacOS" "$app/Resources/licenses"
case "$(uname -m)" in
  arm64) arch=arm64 ;;
  x86_64) arch=x64 ;;
  *) echo "Unsupported Mac architecture" >&2; exit 1 ;;
esac

artifact="native/blue-engine/dist/darwin-$arch/blue-engine"
engine=${BLUE_ENGINE_PATH:-../../$artifact}
if [ -z "${BLUE_ENGINE_PATH:-}" ] && [ ! -x "$engine" ]; then
    # A linked Git checkout can reuse the main checkout's native build.
    common=$(git rev-parse --path-format=absolute --git-common-dir)
    engine="$(dirname "$common")/$artifact"
fi
if [ ! -x "$engine" ]; then
    echo "Build @blue/engine-native or set BLUE_ENGINE_PATH to the executable" >&2
    exit 1
fi

# Replace by rename so rebuilding never overwrites a running executable.
stage() {
    cp "$1" "$2.new"
    mv -f "$2.new" "$2"
}
stage ../../packages/blue-app/assets/blue.icns "$app/Resources/blue.icns"
stage ../../LICENSES/Apache-2.0.txt "$app/Resources/licenses/Apache-2.0.txt"
stage assets/objc2-MIT.txt "$app/Resources/licenses/objc2-MIT.txt"
stage assets/fonts/NOTICE.txt "$app/Resources/licenses/Roboto-NOTICE.txt"
stage "$engine" target/debug/blue-engine
stage "$engine" "$app/MacOS/blue-engine"
stage target/debug/blue-gpui "$app/MacOS/blue-gpui"
cat > "$app/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>org.blue.gpui</string>
<key>CFBundleExecutable</key><string>blue-gpui</string>
<key>CFBundleIconFile</key><string>blue.icns</string>
<key>CFBundleName</key><string>Blue GPUI</string>
<key>CFBundlePackageType</key><string>APPL</string>
</dict></plist>
PLIST
