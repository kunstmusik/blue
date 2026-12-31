"""Synthetic pixels exercise validation only. No GUI, Cargo or Playwright required."""
import hashlib
from pathlib import Path
import struct
import sys
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
import zlib

from compare import PROPERTIES, main, report


def image(width, height, shade):
    def chunk(kind, data):
        return (struct.pack(">I", len(data)) + kind + data
                + struct.pack(">I", zlib.crc32(kind + data)))

    header = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    line = b"\0" + bytes([shade]) * 30 + bytes((width - 10) * 3)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header)
            + chunk(b"IDAT", zlib.compress(line * height, 1)) + chunk(b"IEND", b""))


class ComparisonTests(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        root = Path(temp.name)
        self.gpui, self.electron = root / "native", root / "reference"
        self.output = root / "review.html"
        self.fixture = hashlib.sha256(PROPERTIES.read_bytes()).hexdigest()
        shade = 1
        for directory, app in [(self.gpui, "gpui"), (self.electron, "electron")]:
            lines = ["scenario\tpanel\troute\twidth\theight\tzoom_percent\tscale\tpng_width\tpng_height"
                     "\tsha256\tfixture_sha256"]
            for size, w, h in [("wide", 1200, 900), ("small", 690, 780)]:
                folder = directory / f"{app}-{size}"
                folder.mkdir(parents=True)
                for name, route in [("Properties", "project-information"), ("Realtime", "realtime-render")]:
                    if app == "electron":
                        route = "renderer"
                    data = image(w, h, shade)
                    digest = hashlib.sha256(data).hexdigest()
                    lines.append(f"{size}\t{name}\t{route}\t{w}\t{h}\t100\t1\t{w}\t{h}"
                                 f"\t{digest}\t{self.fixture}")
                    (folder / f"{name}.png").write_bytes(data)
                    shade += 1
            (directory / "capture.tsv").write_text("\n".join(lines) + "\n")

    def review(self):
        return report(self.gpui, self.electron, "properties", "fe12a33", "ab34567", "macOS")

    def test_names_revisions_conditions_and_limits(self):
        html = self.review()
        self.assertEqual(html.count("data:image/png;base64,"), 8)
        self.assertIn(self.fixture, html)
        for expected in ("1200 × 900", "690 × 780", "100%", "1×", "fe12a33", "ab34567",
                         "Night Signals", "Realtime", "native offscreen", "simulated display"):
            self.assertIn(expected, html)

    def test_control_boundaries_constrained_zoom(self):
        fixture = hashlib.sha256(PROPERTIES.with_name("sine.blue").read_bytes()).hexdigest()
        for directory, app in [(self.gpui, "gpui"), (self.electron, "electron")]:
            path = directory / "capture.tsv"
            rows = [path.read_text().splitlines()[0]]
            for size, w, h, zoom in [("wide", 1200, 768, 100), ("small", 900, 650, 120)]:
                for panel, route in [("Score", "cmd-1"), ("BlueLive", "cmd-8")]:
                    actual = 2 * h
                    if app == "gpui":
                        panel += "TopComponent"
                    else:
                        route = "renderer"
                        if size == "small":
                            actual = 1301  # 542 CSS pixels at simulated 2.4x.
                    data = image(2 * w, actual, len(rows) + (10 if app == "electron" else 0))
                    (directory / f"{app}-{size}" / f"{panel}.png").write_bytes(data)
                    rows.append("\t".join(map(str, [size, panel, route, w, h, zoom, 2, 2 * w,
                                                     actual, hashlib.sha256(data).hexdigest(), fixture])))
            path.write_text("\n".join(rows) + "\n")

        def compare():
            return report(self.gpui, self.electron, "boundaries", "fe12a33", "ab34567", "macOS")
        html = compare()
        self.assertEqual(html.count("data:image/png;base64,"), 8)
        self.assertIn("900 × 650 · 120% · 2×", html)
        path.write_text(path.read_text().replace("\t1301\t", "\t1300\t"))
        with self.assertRaisesRegex(ValueError, "pixel size"):
            compare()

    def test_dialog_decisions_and_sine_identity(self):
        fixture = hashlib.sha256(PROPERTIES.with_name("sine.blue").read_bytes()).hexdigest()
        for directory, app in [(self.gpui, "gpui"), (self.electron, "electron")]:
            path = directory / "capture.tsv"
            rows = [path.read_text().splitlines()[0]]
            for size, w, h, zoom in [("wide", 1200, 768, 100), ("small", 900, 650, 120),
                                    ("small-100", 900, 650, 100)]:
                (directory / f"{app}-{size}").mkdir(exist_ok=True)
                for panel, route in [("Ruler", "sine-ruler"), ("Tempo", "tempo-105"),
                                     ("Meter", "meter-9-8"), ("Keep", "tempo-discard"),
                                     ("Color", "tab-orange")]:
                    if app == "electron":
                        panel = "Closed" if panel == "Keep" else panel
                        route = "renderer"
                    data = image(w, h, len(rows) + (20 if app == "electron" else 0))
                    (directory / f"{app}-{size}" / f"{panel}.png").write_bytes(data)
                    rows.append("\t".join(map(str, [size, panel, route, w, h, zoom, 1, w,
                                                    h, hashlib.sha256(data).hexdigest(), fixture])))
            path.write_text("\n".join(rows) + "\n")

        def compare():
            return report(self.gpui, self.electron, "dialogs", "fe12a33", "ab34567", "macOS")
        html = compare()
        self.assertEqual(html.count("data:image/png;base64,"), 30)
        self.assertIn("900 × 650 · 100%", html)
        self.assertIn("electron/Closed", html)
        self.assertIn("gpui/Keep", html)
        path.write_text(path.read_text().replace(fixture, self.fixture))
        with self.assertRaisesRegex(ValueError, "Fixture SHA-256"):
            compare()

    def test_permissions_pair_only_the_shared_project_information(self):
        sine = hashlib.sha256(PROPERTIES.with_name("sine.blue").read_bytes()).hexdigest()
        for directory, app in [(self.gpui, "gpui"), (self.electron, "electron")]:
            path = directory / "capture.tsv"
            rows = [path.read_text().splitlines()[0]]
            panels = [("Properties", "project-properties-display-rows" if app == "gpui" else "renderer")]
            if app == "gpui":
                panels.append(("Scripts", "settings-display-rows"))
                panels.extend((p, "permission-prompt") for p in ["JavaScript", "External", "Clojure"])
            for size, w, h in [("wide", 1200, 900), ("small", 900, 768)]:
                for panel, route in panels:
                    data = image(w, h, len(rows) + (20 if app == "electron" else 0))
                    (directory / f"{app}-{size}" / f"{panel}.png").write_bytes(data)
                    rows.append("\t".join(map(str, [size, panel, route, w, h, 100, 1, w, h,
                                                     hashlib.sha256(data).hexdigest(),
                                                     sine if panel == "Properties" else "-"])))
            path.write_text("\n".join(rows) + "\n")

        def compare():
            return report(self.gpui, self.electron, "permissions", "fe12a33", "ab34567", "macOS")
        html = compare()
        self.assertEqual(html.count("data:image/png;base64,"), 12)
        self.assertEqual(html.count("GPUI only."), 8)
        self.assertNotIn("electron/Clojure", html)
        manifest = self.gpui / "capture.tsv"
        manifest.write_text(manifest.read_text().replace("permission-prompt", "renderer", 1))
        with self.assertRaisesRegex(ValueError, "capture route"):
            compare()

    def test_converter_zoom_and_rounding(self):
        for directory, app in [(self.gpui, "gpui"), (self.electron, "electron")]:
            path = directory / "capture.tsv"
            rows = [path.read_text().splitlines()[0]]
            for size, w, h in [("wide", 1200, 768), ("small", 900, 650)]:
                for zoom in (50, 100, 200, 300):
                    scenario = f"{size}-{zoom}"
                    folder = directory / f"{app}-{scenario}"
                    folder.mkdir()
                    actual = 651 if (app, size, zoom) == ("electron", "small", 300) else h
                    data = image(w, actual, len(rows) + (10 if app == "electron" else 0))
                    (folder / "Dialog.png").write_bytes(data)
                    route = "converter" if app == "gpui" else "renderer"
                    rows.append("\t".join(map(str, [scenario, "Dialog", route, w, h, zoom, 1,
                                                     w, actual, hashlib.sha256(data).hexdigest(), "-"])))
            path.write_text("\n".join(rows) + "\n")

        def compare():
            return report(self.gpui, self.electron, "converter", "fe12a33", "ab34567", "macOS")
        self.assertEqual(compare().count("data:image/png;base64,"), 16)
        path.write_text(path.read_text().replace("\t300\t1", "\t200\t1"))
        with self.assertRaisesRegex(ValueError, "zoom"):
            compare()

    def test_duplicate_missing_mismatched_rows(self):
        path = self.electron / "capture.tsv"
        text = path.read_text()
        for broken in [text + text.splitlines()[-1], "\n".join(text.splitlines()[:-1]),
                       text.replace("\t100\t", "\t120\t"), text.replace("\t1\t", "\t2\t"),
                       text.replace("\t690\t", "\t900\t"), text.replace("renderer", "wrong-route")]:
            path.write_text(broken)
            with self.assertRaises(ValueError):
                self.review()

    def test_swapped_same_size_images(self):
        folder = self.electron / "electron-wide"
        first, second = folder / "Properties.png", folder / "Realtime.png"
        a, b = first.read_bytes(), second.read_bytes()
        first.write_bytes(b)
        second.write_bytes(a)
        with self.assertRaisesRegex(ValueError, "Screenshot SHA-256 mismatch"):
            self.review()

    def test_changed_or_missing_fixture_digest(self):
        path = self.electron / "capture.tsv"
        text = path.read_text()
        for replacement in ("f" * 64, "-", ""):
            path.write_text(text.replace(self.fixture, replacement, 1))
            with self.assertRaisesRegex(ValueError, "Fixture SHA-256 mismatch"):
                self.review()

    def test_blank_wrong_size_and_corrupt_images(self):
        path = self.gpui / "gpui-wide/Properties.png"
        manifest = self.gpui / "capture.tsv"
        text = manifest.read_text()
        original = hashlib.sha256(path.read_bytes()).hexdigest()
        for bad in (image(1200, 900, 0), image(900, 900, 1), b"placeholder",
                    path.read_bytes().replace(b"IDAT", b"xDAT"),
                    (self.electron / "electron-wide/Properties.png").read_bytes()):
            # A correctly hashed file must still pass all pixel and duplicate checks.
            manifest.write_text(text.replace(original, hashlib.sha256(bad).hexdigest()))
            path.write_bytes(bad)
            with self.assertRaises(ValueError):
                self.review()

    def test_missing_final_image_leaves_no_report(self):
        (self.electron / "electron-small/Realtime.png").unlink()
        args = ["compare.py", str(self.gpui), str(self.electron), str(self.output),
                "--gpui-revision", "fe12a33", "--electron-revision", "ab34567", "--platform", "macOS"]
        with patch.object(sys, "argv", args), patch.object(sys, "stderr"), self.assertRaises(SystemExit):
            main()
        self.assertFalse(self.output.exists())

    def test_arbitrary_revision_text_cannot_be_embedded(self):
        with self.assertRaisesRegex(ValueError, "revision"):
            report(self.gpui, self.electron, "properties", "<script>", "ab34567", "macOS")
