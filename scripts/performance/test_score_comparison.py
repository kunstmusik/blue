"""Validate paired headless Score samples without building or running the desktop."""

import csv
import hashlib
import importlib.util
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch


spec = importlib.util.spec_from_file_location(
    "score_comparison", Path(__file__).with_name("score-comparison.py")
)
driver = importlib.util.module_from_spec(spec)
spec.loader.exec_module(driver)

# generated_test.rs omits three warmups for each Generated CSD panel state.
ROWS = [
    f"{study} visible={visible} step={step} {action} bytes=Some({1000 + step}) "
    "command_us=12 pane_us=3 total_us=21"
    for study in ("dense", "syzygyr", "tapePiece")
    for visible in ("false", "true")
    for step in range(4, 24)
    for action in ("edit", "undo", "redo")
]


class ScoreComparisonTests(unittest.TestCase):
    def test_complete_stderr_with_both_line_endings(self):
        for newline in ("\n", "\r\n"):
            with self.subTest(newline=newline):
                samples = driver.parse_samples(newline.join(ROWS) + newline)
                self.assertEqual(len(samples), 360)
                self.assertEqual(samples["dense", "false", 4, "edit"], (1004, 12, 3, 21))
                self.assertEqual(samples["tapePiece", "true", 23, "redo"], (1023, 12, 3, 21))

    def test_missing_or_repeated_sample(self):
        for rows in (ROWS[1:], ROWS + [ROWS[0]], [ROWS[1], *ROWS[1:]]):
            with self.subTest(count=len(rows)), self.assertRaises(ValueError):
                driver.parse_samples("\n".join(rows))

    def test_invalid_measurements_and_keys(self):
        for original, invalid in (
            ("step=4", "step=3"),
            ("visible=false", "visible=unknown"),
            ("edit", "remove"),
            ("Some(1004)", "None"),
            ("Some(1004)", "Some(0)"),
            ("command_us=12", "command_us=-1"),
            ("pane_us=3", "pane_us=bad"),
            ("total_us=21", "total_us=10"),
        ):
            with self.subTest(invalid=invalid), self.assertRaises(ValueError):
                row = ROWS[0].replace(original, invalid)
                driver.parse_samples("\n".join([row, *ROWS[1:]]))

    def test_identical_keys_require_matching_generated_bytes(self):
        samples = driver.parse_samples("\n".join(ROWS))
        readings = {run: samples.copy() for run in ("before-1", "after-1", "after-2", "before-2")}
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "samples.csv"
            driver.write_csv(path, readings)
            self.assertGreater(path.stat().st_size, 0)
            readings["after-2"]["syzygyr", "true", 9, "undo"] = (1010, 12, 3, 21)
            with self.assertRaises(ValueError):
                driver.write_csv(path, readings)

    def test_generated_only_observations_and_csv(self):
        keys = [
            ("dense", "true", step, action)
            for step in range(4, 24)
            for action in ("edit", "undo", "redo")
        ]
        rows = [row for row in ROWS if row.startswith("dense visible=true ")]
        samples = driver.parse_samples("\r\n".join(rows), keys)
        self.assertEqual(set(samples), set(keys))
        for invalid in (rows[1:], rows + [ROWS[0]], [ROWS[0], *rows[1:]], ROWS):
            with self.subTest(count=len(invalid)), self.assertRaises(ValueError):
                driver.parse_samples("\n".join(invalid), keys)

        readings = {run: samples.copy() for run in ("before-1", "after-1", "after-2", "before-2")}
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "generated.csv"
            driver.write_csv(path, readings, keys)
            with path.open(newline="", encoding="utf-8") as stream:
                records = list(csv.DictReader(stream))
            self.assertEqual(
                [
                    (r["study"], r["generated_visible"], int(r["step"]), r["action"])
                    for r in records
                ],
                keys,
            )
            readings["after-2"]["dense", "true", 23, "redo"] = (1024, 12, 3, 21)
            with self.assertRaises(ValueError):
                driver.write_csv(path, readings, keys)

    def test_isolated_order_modes_and_reference_bytes(self):
        reference = driver.parse_samples("\n".join(ROWS))
        binaries = {"before": "old", "after": "new"}
        sources = {"before": "base", "after": "optimized"}
        observed = []

        def measure(binary, source, name, folder, cases, keys, generated_first):
            build = name.split("-")[0]
            self.assertEqual((binary, source), (binaries[build], sources[build]))
            observed.append((folder.name, name))
            mode = folder.name.rsplit("-", 1)[0]
            study = "tapePiece" if mode == "tapePiece" else "dense"
            suffix = "tape_piece" if study == "tapePiece" else "dense"
            self.assertEqual(cases, ["workbench::generated_test::desktop_generated_" + suffix])
            self.assertEqual(generated_first, mode == "direct")
            expected = {k: v for k, v in reference.items()
                        if k[0] == study and (mode != "direct" or k[1] == "true")}
            self.assertEqual(keys, list(expected))
            return expected

        abba = ("before-1", "after-1", "after-2", "before-2")
        baab = ("after-1", "before-1", "before-2", "after-2")
        groups = [
            ("direct-1", abba), ("score-first-1", abba), ("tapePiece-1", abba),
            ("score-first-2", baab), ("direct-2", baab),
            ("direct-3", abba), ("score-first-3", abba),
            ("score-first-4", baab), ("direct-4", baab),
        ]
        with patch.object(driver, "measure", measure), tempfile.TemporaryDirectory() as folder:
            driver.isolate(binaries, sources, Path(folder), reference)
            self.assertEqual(observed, [(group, run) for group, order in groups for run in order])
            # Even if every isolated run agrees, its lengths must match the full matrix.
            changed = reference.copy()
            changed["dense", "true", 9, "edit"] = (1010, 12, 3, 21)
            (Path(folder) / "repeat").mkdir()
            with self.assertRaisesRegex(ValueError, "generated lengths changed"):
                driver.isolate(binaries, sources, Path(folder) / "repeat", changed)


class GeneratedProbeTests(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.source = Path(scratch.name)
        self.file = self.source / "src/workbench/generated_test.rs"
        self.file.parent.mkdir(parents=True)
        self.snippet = b"fn sample() {\n    for visible in [false, true] {\n        for step in 1..=23 {}\n    }\n}\n"
        pin = patch.object(driver, "PROBE_SHA256", hashlib.sha256(self.snippet).hexdigest())
        pin.start()
        self.addCleanup(pin.stop)

    def test_restores_exact_bytes_after_success_or_failure(self):
        for newline in (b"\n", b"\r\n"):
            original = self.snippet.replace(b"\n", newline)
            with self.subTest(newline=newline):
                self.file.write_bytes(original)
                with driver.generated_probe(self.source):
                    probe = self.file.read_bytes()
                    self.assertIn(b"BLUE_MEASURE_GENERATED_FIRST", probe)
                    self.assertIn(b"assert_eq!(w.performance_panel_visible(id, cx), visible)", probe)
                    self.assertIn(b"assert_eq!(w.timeline_host(cx).is_none(), visible)", probe)
                self.assertEqual(self.file.read_bytes(), original)
                with self.assertRaisesRegex(RuntimeError, "build failed"):
                    with driver.generated_probe(self.source):
                        self.assertIn(b"BLUE_MEASURE_GENERATED_FIRST", self.file.read_bytes())
                        raise RuntimeError("build failed")
                self.assertEqual(self.file.read_bytes(), original)

    def test_rejects_source_drift_even_when_the_loop_still_matches(self):
        changed = self.snippet + b"// unrelated edit\n"
        self.file.write_bytes(changed)
        with patch.object(Path, "write_bytes") as write:
            with self.assertRaises(ValueError):
                with driver.generated_probe(self.source):
                    self.fail("entered probe with unrecognized source")
            write.assert_not_called()
        self.assertEqual(self.file.read_bytes(), changed)


if __name__ == "__main__":
    unittest.main()
