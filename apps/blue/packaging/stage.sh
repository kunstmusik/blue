#!/usr/bin/env bash
# Run from the checkout root on the target platform, after engine verification,
# the locked release build, Maven clean verify and the Quarto HTML render.
set -euo pipefail

fail() { echo "Blue staging: $*" >&2; exit 1; }
[[ $# == 3 ]] || fail "Usage: $0 <macos-arm64|linux-x64|windows-x64> <absolute-empty-directory> <version>"
target=$1
out=$2
version=$3
export LC_ALL=C
# shellcheck source=identity.sh
source "$(dirname "$0")/identity.sh"
desktop=apps/blue
java=packages/blue-java/target/distribution
manual=docs/manual/_build/html
zmq=${BLUE_ZMQ_LIBRARY:?Supply the built libzmq shared library}
suffix=
python=python3

if [[ $track == beta || -n ${CI:-} || -n ${GITHUB_ACTIONS:-} ]]; then
    [[ -z ${BLUE_PACKAGE_BINARY+x}${BLUE_PACKAGE_SKIP_JAVA+x}${BLUE_PACKAGE_SKIP_MANUAL+x} ]] ||
        fail "Local rehearsal overrides are prohibited in CI or beta builds"
fi
case "$target" in
    macos-arm64) platform=darwin-arm64; library=libzmq.5.dylib ;;
    linux-x64) platform=linux-x64; library=libzmq.so.5 ;;
    windows-x64)
        platform=win32-x64
        library=libzmq.dll
        suffix=.exe
        python=python
        out=$(cygpath -u "$out")
        zmq=$(cygpath -u "$zmq")
        ;;
    *) fail "Unsupported target: $target" ;;
esac
app=${BLUE_PACKAGE_BINARY:-$desktop/target/release/Blue$suffix}
engine=native/blue-engine/dist/$platform/blue-engine$suffix
[[ "$out" == /* && ! -L "$out" ]] || fail "Expected an absolute staging directory"
[[ "$zmq" == /* && -s "$zmq" ]] || fail "Expected an absolute BLUE_ZMQ_LIBRARY file"
[[ -s "$app" && -s "$engine" ]] || fail "Missing $app or $engine"
mkdir -p "$out"
entries=$(find "$out" -mindepth 1 -print -quit)
[[ -z $entries ]] || fail "Refusing to use a nonempty directory: $out"
bin=$out
resources=$out
if [[ $target == macos-arm64 ]]; then
    contents=$out/Blue.app/Contents
    bin=$contents/MacOS
    resources=$contents/Resources
    mkdir -p "$bin" "$resources"
fi
cp "$app" "$bin/Blue$suffix"
cp "$engine" "$bin/blue-engine$suffix"
cp -L "$zmq" "$bin/$library"
chmod 755 "$bin/Blue$suffix" "$bin/blue-engine$suffix" "$bin/$library"

# The engine's build verifier owns toolchain and system dependency checks.
# Verify the actual copies here, before ad hoc signing changes their hashes.
"$python" - "$platform" "$bin" "$library" <<'PY'
import ctypes
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

target, folder, library = sys.argv[1:]
def require(ok, message):
    if not ok:
        sys.exit("Blue staging: " + message)

platform, arch = target.split("-")
require(sys.platform == platform, "Use a native runner for " + target)
suffix = ".exe" if platform == "win32" else ""
app = Path(folder, "Blue" + suffix)
engine = Path(folder, "blue-engine" + suffix)
client = Path(folder, library)
manifest = json.loads(Path("native/blue-engine/dist", target, "artifact.json").read_bytes())
for key, expected in {
    "schemaVersion": 1, "protocolVersion": 2, "platform": platform, "arch": arch,
    "executableName": engine.name, "buildType": "Release",
    "sha256": hashlib.sha256(engine.read_bytes()).hexdigest(),
}.items():
    require(manifest.get(key) == expected, "Wrong engine " + key)
if os.getenv("CI") or os.getenv("GITHUB_ACTIONS"):
    head = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
    require(manifest.get("sourceRevision") == head, "Engine is from another revision")

def report(*args):
    return subprocess.check_output(args, text=True, errors="replace")

for binary in (app, engine, client):
    if platform == "darwin":
        valid = "arm64" in report("lipo", "-archs", binary).split()
        if os.getenv("GITHUB_ACTIONS"):
            metadata = report("xcrun", "vtool", "-arch", "arm64", "-show-build", binary)
            fields = dict(line.split() for line in metadata.splitlines() if len(line.split()) == 2)
            minimum = fields.get("minos", "")
            require(fields.get("platform") == "MACOS" and minimum, "Missing macOS version for " + str(binary))
            print(binary.name, "minimum macOS", minimum)
            version = tuple(map(int, minimum.split(".")))
            require(version <= (15, 0, 0), "Requires macOS newer than 15.0: " + str(binary))
    elif platform == "linux":
        valid = "x86-64" in report("file", "-b", binary)
    else:
        valid = "8664 machine (x64)" in report("dumpbin", "/headers", binary)
    require(valid, "Unexpected architecture for " + str(binary))

inspect = {"darwin": ["otool", "-L"], "linux": ["readelf", "-d"], "win32": ["dumpbin", "/dependents"]}
if "libsodium" in report(*inspect[platform], client).lower():
    require(os.getenv("BLUE_PACKAGE_BINARY"), "libzmq must link libsodium statically")
    print("Local rehearsal only: libzmq depends on external libsodium", file=sys.stderr)

# Verify the staged executable without a display or an existing user profile.
with tempfile.TemporaryDirectory() as profile:
    env = os.environ.copy()
    env.update(dict.fromkeys(("HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA", "XDG_CONFIG_HOME",
                              "XDG_DATA_HOME", "XDG_CACHE_HOME"), profile))
    startup = subprocess.run([app, "--blue-package-probe"], capture_output=True, timeout=15,
                             cwd=profile, env=env)
    require(startup.returncode == 0 and startup.stdout == b"blue-package-probe-v1\n",
            f"Desktop probe failed ({startup.returncode}): {startup.stdout[:512]!r} {startup.stderr[:512]!r}")
    require(not any(Path(profile).iterdir()), "Desktop probe wrote to the profile")

zmq = ctypes.CDLL(str(client))
parts = [ctypes.c_int() for _ in range(3)]
zmq.zmq_version.restype = None
zmq.zmq_version(*(ctypes.byref(part) for part in parts))
require([part.value for part in parts] == [4, 3, 5], "Expected libzmq 4.3.5")
require(zmq.zmq_has(b"curve") == 1, "libzmq lacks CURVE")
probe = json.loads(subprocess.check_output([engine, "--probe-csound", "--json"], timeout=10))
require(probe.get("ready") is True and probe.get("csound", {}).get("runtimeScoreHost") == "available",
        "The Csound 7 runtime Score host is unavailable")
identity = probe.get("engine", {})
for key in ("sourceRevision", "protocolVersion"):
    require(manifest.get(key) and identity.get(key) == manifest[key],
            "Engine probe disagrees with manifest: " + key)
features = set(identity.get("features", []))
required = {"runtime-score-shared-v1", "runtime-score-shared-stock-v1", "live-mixer-v2",
            "live-mixer-instr-v1", "live-mixer-routing-v1", "live-orchestra-v1",
            "live-orchestra-structural-v1"}
require(required <= features, "Missing engine features: " + ", ".join(sorted(required - features)))
PY

printf '%s\n' "$version" > "$resources/blue-version.txt"
sh "$desktop/examples-bundle.sh" examples "$resources"
if [[ ${BLUE_PACKAGE_SKIP_JAVA:-0} != 1 ]]; then
    for item in blue-java.jar NOTICE-BLUE-JAVA.txt THIRD_PARTY_NOTICES.md source/pom.xml \
        source/LICENSE pythonLib/blue/pmask/COPYING pythonLib/blue/jythonconsole/COPYING \
        licenses/{Apache-2.0,BSD-2-Clause,EPL-1.0,EPL-2.0,GPL-2.0,Jython-LICENSE,MPL-2.0,jsoup-MIT,slf4j-MIT,wxWindows-Library-License-3.1}.txt; do
        [[ -s "$java/$item" ]] || fail "Missing Java distribution file $item"
    done
    cp -R "$java"/{blue-java.jar,pythonLib,licenses,source,NOTICE-BLUE-JAVA.txt,THIRD_PARTY_NOTICES.md} "$resources/"
fi
if [[ ${BLUE_PACKAGE_SKIP_MANUAL:-0} != 1 ]]; then
    [[ -s "$manual/index.html" ]] || fail "Missing rendered Blue manual"
    cp -R "$manual" "$resources/manual"
    cp docs/manual/COPYING.GFDL "$resources/manual/"
    if grep -Fq '<meta name="generator" content="quarto-1.10.18">' "$manual/index.html"; then
        [[ -s docs/site/quarto-1.10.18-NOTICES.md ]] || fail "Missing Quarto asset notices"
        cp docs/site/quarto-1.10.18-NOTICES.md "$resources/manual/QUARTO-NOTICES.md"
    elif [[ $track == beta ]]; then
        fail "Render the beta manual with the reviewed Quarto 1.10.18 release"
    fi
fi
sh "$desktop/notices.sh" stage "$resources/licenses"
sh "$desktop/notices.sh" check "$resources/licenses"
if [[ $track == beta ]]; then
    "$python" "$desktop/packaging/cargo-notices.py" stage "$target" "$resources/licenses"
fi
cat > "$resources/licenses/ZeroMQ-client.txt" <<'NOTICE'
Blue's desktop client uses libzmq 4.3.5 (MPL-2.0.txt) with static
libsodium 1.0.22 (libsodium-ISC.txt). Sources:
https://github.com/zeromq/libzmq/tree/v4.3.5
https://github.com/microsoft/vcpkg/tree/9d7f79f56ae1a9b4704d6a7fb8237e347a974133/ports/zeromq
https://github.com/jedisct1/libsodium/tree/1.0.22-RELEASE
NOTICE

if [[ $target == macos-arm64 ]]; then
    cp "$desktop/assets/blue.icns" "$resources/"
    cat > "$contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>$bundle_id</string>
<key>CFBundleExecutable</key><string>Blue</string>
<key>CFBundleIconFile</key><string>blue.icns</string>
<key>CFBundleName</key><string>$bundle_name</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$short</string>
<key>CFBundleVersion</key><string>$bundle_version</string>
<key>CFBundleGetInfoString</key><string>Blue $version</string>
</dict></plist>
PLIST
    plutil -lint "$contents/Info.plist"
    codesign --force --sign - "$bin/$library"
    codesign --force --sign - "$bin/blue-engine"
    codesign --force --sign - "$out/Blue.app"
    codesign --verify --deep --strict "$out/Blue.app"
fi
