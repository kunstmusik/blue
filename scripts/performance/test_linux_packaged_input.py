"""No display, hardware or installed application required."""

from contextlib import chdir, contextmanager
import importlib.util
import json
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, call, patch

spec = importlib.util.spec_from_file_location(
    "probe", Path(__file__).with_name("linux-packaged-input.py"))
probe = importlib.util.module_from_spec(spec)
spec.loader.exec_module(probe)


def footer(kind, selected, center_y=490):
    bounds = ([(495, 571), (579, 673), (681, 757)] if kind == "close"
              else [(597, 673), (681, 757)])

    def color(x, y):
        for i, (left, right) in enumerate(bounds):
            if left <= x < right:
                if -16 <= y - center_y < 16:
                    return ("172b49", "b1333a", "2463b8")[i]
                if i in selected and y - center_y in (-20, -19, 18, 19):
                    return "65adff"
        return "0a101b"

    return color


class InputTests(unittest.TestCase):
    def test_focus_must_be_unique_and_on_the_expected_button(self):
        for kind, edges in probe.EDGES.items():
            for row, edge in enumerate(edges):
                def color(x, y):
                    return probe.FOCUS if y == edge else probe.NORMAL

                self.assertTrue(probe.highlighted(color, kind, row))
                self.assertEqual(probe.button_centers(color, kind, row)[row], (600, edge + 16))
                self.assertFalse(probe.highlighted(color, kind, (row + 1) % len(edges)))
                self.assertFalse(probe.highlighted(lambda x, y: probe.FOCUS, kind, row))
                self.assertFalse(probe.highlighted(
                    lambda x, y: color(x, y) if x == 510 else probe.NORMAL, kind, row))

    def test_footer_requires_each_fill_and_exactly_one_expected_ring(self):
        for kind, xs in [("close", (535, 627, 719)), ("revert", (635, 719))]:
            for i, x in enumerate(xs):
                y = 480 + i * 9
                color = footer(kind, [i], y)
                self.assertEqual(probe.button_centers(color, kind, i),
                                 tuple((center, y) for center in xs))
                other = (i + 1) % len(xs)
                for invalid in (footer(kind, []), footer(kind, [other]),
                                footer(kind, [i, other]),
                                lambda a, b: "0a101b" if (a, b) == (x + 16, y + 19)
                                else color(a, b),
                                lambda a, b: "2463b8" if (a, b) == (xs[0] - 16, y - 10)
                                else color(a, b)):
                    self.assertIsNone(probe.button_centers(invalid, kind, i))

    def test_simultaneous_old_and_new_layouts_are_ambiguous(self):
        new = footer("close", [0])

        def color(x, y):
            if x in (510, 734) and y in (424, 462, 500):
                return "99d5ff" if y == 424 else "6498d4"
            return new(x, y)

        self.assertIsNone(probe.button_centers(color, "close", 0))

    def test_decisions_require_stable_layout_and_use_verified_click_coordinates(self):
        with (tempfile.TemporaryDirectory() as root, patch.object(probe, "X") as keys,
              patch.object(probe, "wait", lambda _, check, label: probe.require(check(), label)),
              patch.object(probe, "screen") as screen, patch.object(probe, "click") as click):
            path = Path(root) / "sine.blue"
            path.write_bytes(b"original")
            cancel = footer("close", [0])
            screen.return_value = cancel
            probe.decide(None, path, b"original", "close", "click", 1)
            click.assert_called_once_with(627, 490)
            screen.side_effect = [cancel, cancel, footer("close", [1], 500)]
            with self.assertRaisesRegex(ValueError, "choice 1"):
                probe.decide(None, path, b"original", "close", ("Tab", "Return"), 1)
            keys.assert_called_with("key", "Tab")

    def test_clean_title_cannot_hide_a_marker_and_dirty_requires_one(self):
        app = SimpleNamespace(pid=123)
        for dirty, count in [(False, 44), (True, 0)]:
            title = "Blue - sine.blue - [modified]" if dirty else "Blue - sine.blue"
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
        def color(x, y):
            return "e9b36e" if (x, y) == (100, 645) else "1a1a2e"

        for full in ["warning · P-PPQ", probe.WARNING + "\n", probe.WARNING]:
            events = Mock()
            with (patch.object(probe, "click", events.click), patch.object(probe, "X", events.X),
                  patch.object(probe, "screen", return_value=color),
                  patch.object(probe, "clipboard", side_effect=[None, "warning · P-PPQ", full]),
                  patch.object(probe, "wait",
                               lambda _, check, label: probe.require(check(), label))):
                if full == probe.WARNING:
                    probe.copy_warning(None)
                else:
                    with self.assertRaisesRegex(ValueError, "complete project warning"):
                        probe.copy_warning(None)
            self.assertEqual(events.mock_calls, [
                call.X("key", "ctrl+shift+o"),
                call.click(113, 620),
                call.X("mousemove", "11", "647", "mousedown", "1", "mousemove", "129", "647",
                       "sleep", "0.12", "mouseup", "1"),
                call.X("key", "ctrl+c"),
                call.X("key", "ctrl+a", "ctrl+c"),
            ])

    def test_copy_waits_for_project_messages_to_paint(self):
        def engine_color(x, y):
            return "6b9ee8" if (x, y) == (100, 645) else "1a1a2e"

        with (patch.object(probe, "click"), patch.object(probe, "X") as keys,
              patch.object(probe, "screen", return_value=engine_color),
              patch.object(probe, "clipboard") as clipboard,
              patch.object(probe, "wait",
                           lambda _, check, label: probe.require(check(), label))):
            with self.assertRaisesRegex(ValueError, "Project Messages text"):
                probe.copy_warning(None)
            keys.assert_called_once_with("key", "ctrl+shift+o")
            clipboard.assert_not_called()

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
