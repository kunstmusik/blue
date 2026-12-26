#!/usr/bin/env bash
# Build the loadable GPUI client separately from the statically linked engine.
# Run from the repository root after setup-blue-build, on the target machine.
set -euo pipefail

case "${1:-}" in
    macos-arm64) base=blue-arm64-osx; name=libzmq.5.dylib ;;
    linux-x64) base=blue-x64-linux; name=libzmq.so.5 ;;
    windows-x64) base=blue-x64-windows; name=libzmq.dll ;;
    *) echo "Usage: bash $0 macos-arm64|linux-x64|windows-x64" >&2; exit 2 ;;
esac

root=${VCPKG_ROOT:?Set VCPKG_ROOT to the bootstrapped Blue Engine checkout}
temp=${RUNNER_TEMP:-${TMPDIR:-/tmp}}
python=python3
if [[ $1 == windows-x64 ]]; then
    root=$(cygpath -u "$root")
    temp=$(cygpath -u "$temp")
    python=python
fi
root=$(cd "$root" && pwd)
baseline=9d7f79f56ae1a9b4704d6a7fb8237e347a974133
if [[ $(git -C "$root" rev-parse HEAD) != "$baseline" ]] ||
   ! grep -Eq "\"builtin-baseline\":[[:space:]]*\"$baseline\"" native/blue-engine/vcpkg.json; then
    echo "Use the reviewed Blue Engine vcpkg baseline $baseline" >&2
    exit 1
fi
git -C "$root" diff --exit-code HEAD -- ports/zeromq ports/libsodium

# Keep the engine install tree untouched. Only build the client and its dependencies.
work=$(mktemp -d "$temp/blue-zmq.XXXXXXXX")
triplet="$base-client"
mkdir "$work/triplets"
cp "native/blue-engine/triplets/$base.cmake" "$work/triplets/$triplet.cmake"
cat >> "$work/triplets/$triplet.cmake" <<'CMAKE'

set(VCPKG_BUILD_TYPE release)
if(VCPKG_CMAKE_SYSTEM_NAME STREQUAL "Darwin")
    set(VCPKG_OSX_DEPLOYMENT_TARGET "15.0")
endif()
if(PORT STREQUAL "zeromq")
    set(VCPKG_LIBRARY_LINKAGE dynamic)
    # The pinned port otherwise derives WITH_LIBSODIUM_STATIC from BUILD_STATIC.
    list(APPEND VCPKG_CMAKE_CONFIGURE_OPTIONS "-DWITH_LIBSODIUM_STATIC=ON")
elseif(PORT STREQUAL "libsodium")
    set(VCPKG_LIBRARY_LINKAGE static)
    list(APPEND VCPKG_MAKE_CONFIGURE_OPTIONS "--with-pic")
endif()
CMAKE
cat > "$work/vcpkg.json" <<JSON
{
  "builtin-baseline": "$baseline",
  "dependencies": [{"name": "zeromq", "features": ["sodium"]}]
}
JSON
(
    cd "$work"
    "$root/vcpkg" install --triplet "$triplet" --overlay-triplets=triplets
)

# Materialize the Unix soname symlink or rename the toolset-specific MSVC DLL.
# Check the actual standalone copy with the loader before giving it to staging.
"$python" - "$work" "$triplet" "$name" <<'PY'
import ctypes
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys

work = Path(sys.argv[1]).resolve()
prefix = work / "vcpkg_installed" / sys.argv[2]
library = work / sys.argv[3]
for port, notice in [("zeromq", "MPL-2.0.txt"), ("libsodium", "libsodium-ISC.txt")]:
    installed = prefix / "share" / port / "copyright"
    # The repository's MPL text has one extra trailing space.
    if installed.read_bytes().split() != (Path("LICENSES") / notice).read_bytes().split():
        raise SystemExit(f"Review changed {port} notice before packaging")

if sys.platform == "win32":
    (source,) = (prefix / "bin").glob("libzmq*.dll")
else:
    source = prefix / "lib" / library.name
shutil.copyfile(source, library)

def inspect(*command):
    report = subprocess.check_output([*command, str(library)], text=True)
    print(report, flush=True)
    return report.splitlines()

# Only OS and compiler runtimes may remain; in particular no shared sodium.
if sys.platform == "darwin":
    # otool lists the dylib's own install name before its dependencies.
    deps = [line.strip() for line in inspect("otool", "-L")[2:]]
    unexpected = [d for d in deps if not d.startswith(("/usr/lib/", "/System/Library/"))]
elif sys.platform == "win32":
    deps = [line.strip().lower() for line in inspect("dumpbin", "/dependents")
            if line.strip().lower().endswith(".dll")
            and not line.lower().startswith("dump of file ")]
    allowed = r"(advapi32|bcrypt|iphlpapi|kernel32|rpcrt4|ws2_32|ucrtbase|api-ms-win-crt-[\w-]+|msvcp140\w*|vcruntime140\w*)\.dll"
    unexpected = [d for d in deps if not re.fullmatch(allowed, d)]
else:
    deps = [line.strip() for line in inspect("ldd") if line.strip()]
    allowed = r"(linux-vdso|ld-linux-x86-64|lib(c|dl|gcc_s|m|pthread|rt|stdc\+\+))\.so\.\d+"
    unexpected = [d for d in deps if "not found" in d or
                  not re.fullmatch(allowed, Path(d.split()[0]).name)]
if not deps or unexpected:
    raise SystemExit(f"Unexpected libzmq dependencies: {unexpected}")

zmq = ctypes.CDLL(str(library))
version = [ctypes.c_int() for _ in range(3)]
zmq.zmq_version.restype = None
zmq.zmq_version(*(ctypes.byref(n) for n in version))
if [n.value for n in version] != [4, 3, 5] or zmq.zmq_has(b"curve") != 1:
    raise SystemExit("Expected libzmq 4.3.5 with CURVE")
assignment = f"BLUE_ZMQ_LIBRARY={library}"
print(assignment)
if os.environ.get("GITHUB_ENV"):
    with open(os.environ["GITHUB_ENV"], "a", encoding="utf-8") as env:
        print(assignment, file=env)
PY
