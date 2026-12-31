"""Collect locked, target-specific third-party notices for a release payload."""

from collections import defaultdict
import json
from pathlib import Path
import re
import subprocess
import sys
import xml.etree.ElementTree as ET

APP = Path(__file__).resolve().parents[1]
ROOT = APP.parents[1]
TARGETS = {
    "macos-arm64": "aarch64-apple-darwin",
    "linux-x64": "x86_64-unknown-linux-gnu",
    "windows-x64": "x86_64-pc-windows-msvc",
}
# Registry archives missing an MIT text. The notices in the bundle include
# the source revisions and attributions for these families.
MIT = {
    "block2": "objc2-MIT.txt",
    "objc-sys": "objc2-MIT.txt",
    "rquickjs-core": "rquickjs-MIT.txt",
    "rquickjs-sys": "rquickjs-MIT.txt",
    "tree-sitter-javascript": "tree-sitter-javascript-MIT.txt",
    "tree-sitter-python": "tree-sitter-python-MIT.txt",
    "tree-sitter-json": "Cargo-MIT.txt",
    "harfrust": "Cargo-MIT.txt",
    "rust-i18n-macro": "Cargo-MIT.txt",
    "rust-i18n-support": "Cargo-MIT.txt",
    "seahash": "Cargo-MIT.txt",
    "taffy": "Cargo-MIT.txt",
    "zed-xim-ctext": "Cargo-MIT.txt",
    "zed-xim-parser": "Cargo-MIT.txt",
}
EXTRA = {
    "freetype-sys": ["freetype2/LICENSE.TXT", "freetype2/docs/FTL.TXT",
                     "freetype2/src/bdf/README", "freetype2/src/pcf/README"],
    "regex-syntax": ["src/unicode_tables/LICENSE-UNICODE"],
    "rfd": ["src/backend/xdg_desktop_portal/window_identifier/LICENSE"],
    "ring": ["src/polyfill/once_cell/LICENSE-APACHE", "src/polyfill/once_cell/LICENSE-MIT",
             "third_party/fiat/LICENSE"],
    "rquickjs-sys": ["quickjs/LICENSE"],
    "tracing-core": ["src/spin/LICENSE"],
    "tree-sitter": ["src/unicode/LICENSE", "src/wasm-stdlib/libc/LICENSE"],
    "wayland-protocols": ["protocols/COPYING"],
    "wayland-protocols-plasma": ["plasma-wayland-protocols/COPYING.LIB"],
}


def cargo(*args):
    return subprocess.check_output(["cargo", *args, "--locked"], cwd=APP).decode("utf-8")


def packages(target):
    # Cargo metadata alone includes tests, build scripts and inactive features.
    tree = cargo("tree", "--target", target, "--edges", "normal", "--prefix", "none",
                 "--format", "{p}", "--color", "never")
    wanted = {tuple(line.split()[:2]) for line in tree.splitlines()}
    data = json.loads(cargo("metadata", "--format-version", "1", "--filter-platform", target))
    inventory = json.loads((ROOT / "rust/licenses/gpui.json").read_bytes())
    selected = {}
    for crate in data["packages"]:
        name, version = crate["name"], crate["version"]
        key = (name, "v" + version)
        if key not in wanted:
            continue
        source = crate["source"]
        if source is None:
            source = Path(crate["manifest_path"]).relative_to(ROOT).as_posix()
        elif source == "registry+https://github.com/rust-lang/crates.io-index":
            source = "crates.io"
        if (key in selected
                or inventory.get(f"{name}@{version} {source}") != crate["license"]):
            sys.exit(f"Review Cargo license or source for {name} {version}")
        selected[key] = crate
    if not wanted or wanted != selected.keys():
        sys.exit(f"Unresolved Cargo packages: {wanted - selected.keys()}")
    return (selected[key] for key in sorted(selected) if selected[key]["source"])


def generate(target):
    texts = defaultdict(list)
    lines = [
        f"Blue desktop normal Cargo dependencies for {target} (includes proc macros).",
        "Upstream sources are available at the exact crate URLs below.",
        "For alternative terms Blue uses Apache-2.0 where offered, otherwise MIT where offered.",
        "The complete Apache-2.0 and MPL-2.0 texts are also in this directory.",
        "SQLite public-domain sources are included in libsqlite3-sys.",
    ]
    for crate in packages(target):
        name, version, terms = crate["name"], crate["version"], crate["license"]
        label = f"{name} {version}"
        root = Path(crate["manifest_path"]).parent
        source = crate["source"]
        if source.startswith("registry+"):
            source = f"https://crates.io/api/v1/crates/{name}/{version}/download"
        lines.extend(["", f"{label} ({terms})", source])
        files = sorted(f for f in root.iterdir() if f.is_file() and re.match(
            r"^(LICEN[CS]E|COPYING|COPYRIGHT|NOTICE|UNLICENSE)([.-]|$)", f.name, re.I))
        if not files:
            if "Apache-2.0" in terms:
                lines.append("See Apache-2.0.txt")
            elif terms == "MIT" and (name.startswith("objc2") or name in MIT):
                lines.append("See " + MIT.get(name, "objc2-MIT.txt"))
            else:
                sys.exit("Missing license text for " + label)
        if name == "freetype-sys":
            lines.append("Portions of this software are copyright © 1996–2023 "
                         "The FreeType Project (www.freetype.org). All rights reserved.")
        files.extend(root / f for f in EXTRA.get(name, []))
        for path in files:
            text = path.read_text(encoding="utf-8").strip()
            if not text or path.is_symlink():
                sys.exit(f"Invalid notice: {path}")
            texts[text].append(f"{label} / {path.relative_to(root).as_posix()}")
        if name in ("wayland-protocols", "wayland-protocols-plasma"):
            for xml in sorted(root.rglob("*.xml")):
                copyright = ET.parse(xml).findtext("copyright")
                if copyright:
                    texts[copyright.strip()].append(f"{label} / {xml.name}")
    for text, origins in texts.items():
        lines.extend(["", "=" * 72, *origins, "", text])
    return ("\n".join(lines) + "\n").encode("utf-8")


if __name__ == "__main__":
    mode, target_id, folder = sys.argv[1:]
    destination = Path(folder) / "Cargo-NOTICES.txt"
    expected = generate(TARGETS[target_id])
    if mode == "stage":
        with destination.open("xb") as output:
            output.write(expected)
    elif mode != "check":
        sys.exit("Expected stage or check")
    if destination.is_symlink() or destination.read_bytes() != expected:
        sys.exit("Missing or changed Cargo notices")
