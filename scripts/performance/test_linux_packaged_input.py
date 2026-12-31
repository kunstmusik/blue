"""No display, hardware or installed application required."""

from contextlib import chdir, contextmanager
import importlib.util
import json
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location(
    "probe", Path(__file__).with_name("linux-packaged-input.py"))
probe = importlib.util.module_from_spec(spec)
spec.loader.exec_module(probe)


class InputTests(unittest.TestCase):
    def test_focus_must_be_unique_and_on_the_expected_button(self):
        for kind, edges in probe.EDGES.items():
            for row, edge in enumerate(edges):
                def color(x, y):
                    return probe.FOCUS if y == edge else probe.NORMAL

                self.assertTrue(probe.highlighted(color, kind, row))
                self.assertFalse(probe.highlighted(color, kind, (row + 1) % len(edges)))
                self.assertFalse(probe.highlighted(lambda x, y: probe.FOCUS, kind, row))
                self.assertFalse(probe.highlighted(
                    lambda x, y: color(x, y) if x == 510 else probe.NORMAL, kind, row))

    def test_clean_title_cannot_hide_a_marker_and_dirty_requires_one(self):
        app = SimpleNamespace(pid=123)
        for dirty, count in [(False, 44), (True, 0)]:
            title = probe.DIRTY if dirty else probe.CLEAN
            def observe(_, check, label):
                self.assertFalse(check())
                self.assertFalse(check())
                self.assertFalse(check())
                self.assertTrue(check())

            expected = 44 if dirty else 0
            samples = iter([count, count, expected, expected])
            with (patch.object(probe, "X", side_effect=["12", title] * 4),
                  patch.dict(probe.ZOOM, flag_pixels=lambda: next(samples)),
                  patch.object(probe, "wait", observe)):
                probe.observe_editor(app, dirty)

    def test_no_decision_after_premature_write(self):
        with (tempfile.TemporaryDirectory() as root, patch.object(probe, "X") as keys,
              patch.object(probe, "wait"), patch.object(probe, "click") as click):
            path = Path(root) / "sine.blue"
            path.write_bytes(b"saved before decision")
            with self.assertRaisesRegex(ValueError, "overwritten"):
                probe.decide(None, path, b"original", "close", "click", 2)
            click.assert_not_called()
            self.assertEqual(keys.call_count, 2)

    def test_clipboard_requires_both_the_selected_range_and_the_complete_message(self):
        for full in ["warning · P-PPQ", probe.WARNING + "\n", probe.WARNING]:
            with (patch.object(probe, "click"), patch.object(probe, "X"),
                  patch.object(probe, "screen", return_value=lambda x, y: "1a1a2e"),
                  patch.object(probe, "clipboard", side_effect=[None, "warning · P-PPQ", full]),
                  patch.object(probe, "wait",
                               lambda _, check, label: probe.require(check(), label))):
                if full == probe.WARNING:
                    probe.copy_warning(None)
                else:
                    with self.assertRaisesRegex(ValueError, "complete project warning"):
                        probe.copy_warning(None)

    def test_each_case_uses_an_isolated_project_and_collects_its_own_failure(self):
        paths = []

        def profile(name):
            Path(name).mkdir()
            return {}, None

        @contextmanager
        def opened(_, env, path):
            paths.append(path)
            self.assertFalse(path.with_suffix(".blue~").exists())
            path.with_suffix(".blue~").touch()
            yield SimpleNamespace(pid=3)

        with (tempfile.TemporaryDirectory() as root, chdir(root),
              patch.dict(probe.R, opened=opened, profile=profile, digest=lambda _: "hash"),
              patch.object(probe, "exercise", side_effect=TimeoutError("missing decision"))):
            Path("sine.blue").write_bytes(probe.W["FIXTURE"].read_bytes())
            probe.trial("Blue", "hash")
            report = json.loads(Path("result.json").read_text())
            self.assertEqual(len({p.parent for p in paths}), 8)
            self.assertEqual(report["cases"], [])
            self.assertEqual(report["errors"], {p.parent.name: "missing decision" for p in paths})


if __name__ == "__main__":
    unittest.main()
