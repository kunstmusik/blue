#!/bin/sh
# Make a local, unsigned app for launching Blue from Finder.
set -eu
cd "$(dirname "$0")"
node ../../rust/toolchain.mjs gpui build --locked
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
    echo "Missing executable $engine. Build @blue/engine-native or set BLUE_ENGINE_PATH to the executable" >&2
    exit 1
fi

# Replace by rename so rebuilding never overwrites a running executable.
stage() {
    cp "$1" "$2.new"
    mv -f "$2.new" "$2"
}
# Stage the storage helper and its own notices as one distribution. A
# standalone Cargo export can supply the directory from a reference build.
libraries=${BLUE_LIBRARY_BUNDLE:-}
if [ -z "$libraries" ] && [ -d ../../packages/blue-cli/node_modules/esbuild ]; then
    node ../../rust/libraries/build.mjs
    libraries=../../rust/target/libraries
fi
if [ -n "$libraries" ]; then
    sh library-bundle.sh "$libraries" "$app/Resources/libraries"
elif [ -f "$app/Resources/libraries/blue-libraries.cjs" ]; then
    echo "Set BLUE_LIBRARY_BUNDLE or build in a clean target to avoid reusing an old library helper." >&2
    exit 1
else
    echo "Packaging without the optional library helper." >&2
fi
stage assets/blue.icns "$app/Resources/blue.icns"
sh examples-bundle.sh ../../examples "$app/Resources"
# The manual is built separately with Quarto. Standalone source exports can
# omit the rendered book. Clear any previous copy in that case.
manual_src=../../docs/manual/_build/html
manual_dest="$app/Resources/manual"
if [ -s "$manual_src/index.html" ]; then
    (
        staging=$(mktemp -d "$app/Resources/.manual.XXXXXX")
        trap 'rm -rf "$staging"' EXIT
        cp -R "$manual_src/." "$staging/"
        cp ../../docs/manual/COPYING.GFDL "$staging/COPYING.GFDL"
        cmp ../../docs/manual/COPYING.GFDL "$staging/COPYING.GFDL"
        rm -rf "$manual_dest"
        mv "$staging" "$manual_dest"
    )
else
    rm -rf "$manual_dest"
    echo "Packaging without the Blue Manual. Run quarto render docs/manual --to html to include it." >&2
fi
sh notices.sh stage "$app/Resources/licenses"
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
