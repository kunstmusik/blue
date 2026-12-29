"""Validate paired headless Score samples without building or running the desktop."""

import importlib.util
import tempfile
import unittest
from pathlib import Path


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


if __name__ == "__main__":
    unittest.main()
