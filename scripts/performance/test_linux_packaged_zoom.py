"""Deterministic checks for the installed zoom diagnostic, without an X server."""

from contextlib import contextmanager, redirect_stdout
import importlib.util
import io
import json
import os
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location(
    "zoom", Path(__file__).with_name("linux-packaged-zoom.py"))
zoom = importlib.util.module_from_spec(spec)
spec.loader.exec_module(zoom)


class ZoomTests(unittest.TestCase):
    def test_marker_area_distinguishes_the_four_levels(self):
        for target, pixels in [(100, 44), (110, 54), (120, 65), (130, 77)]:
            self.assertEqual([p for p in zoom.LEVELS if zoom.matches(pixels, p)], [target])
        for pixels in [0, 1, 90]:
            self.assertFalse(any(zoom.matches(pixels, p) for p in zoom.LEVELS))

    def test_restore_rejects_a_stale_level_and_requires_two_reference_frames(self):
        event = {}
        app = SimpleNamespace(poll=lambda: None, returncode=None)
        with (patch.object(zoom, "flag_pixels", side_effect=[44, 44, 55, 55, 54, 0, 54, 54]),
              patch.object(zoom.time, "sleep")):
            self.assertEqual(zoom.observe(app, event, 110, 0, 54), 54)
        self.assertEqual(len(event["samples_us_pixels"]), 8)
        self.assertEqual(event["first_of_pair_us"], event["samples_us_pixels"][6][0])

    def exercise(self, count, *, ignore_restore=False, corrupt_exit=False, replace=False):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            preference = root / "Blue/zoom-percent"
            preference.parent.mkdir()
            project = root / "sine.blue"
            project.write_bytes(zoom.WORKLOAD["FIXTURE"].read_bytes())
            image = root / "Blue.bin"
            image.write_bytes(b"initial")
            digest = zoom.ROLLBACK["digest"](image)
            level = None
            launches = []
            titles = []

            @contextmanager
            def opened(launcher, env, path):
                nonlocal level
                self.assertEqual(path, project)
                level = 100 if ignore_restore or not launches else int(preference.read_text())
                launches.append(level)
                yield SimpleNamespace(pid=len(launches), poll=lambda: None, returncode=None)
                level = None
                if replace:
                    update = root / "update"
                    update.write_bytes(b"updated")
                    update.replace(image)
                if corrupt_exit:
                    preference.write_text("200")

            def key(command, binding):
                nonlocal level
                self.assertEqual(command, "key")
                if binding == "ctrl+m":
                    tree = zoom.ET.parse(project)
                    markers = zoom.ET.SubElement(tree.getroot(), "markersList")
                    markers.append(zoom.ET.fromstring(
                        '<marker name="Marker 1"><time type="BEATS">'
                        '<csoundBeats>0</csoundBeats></time></marker>'))
                    tree.write(project)
                elif binding != "ctrl+s":
                    self.assertIn(binding, ("ctrl+0", "ctrl+shift+equal"))
                    level = 100 if binding == "ctrl+0" else level + 10
                    preference.write_text(str(level))

            def pixels():
                return {None: 0, 100: 44, 110: 54, 120: 65, 130: 77}[level]

            row = {"launches": []}
            with (patch.dict(os.environ, XDG_CONFIG_HOME=folder),
                  patch.object(Path, "cwd", return_value=root),
                  patch.dict(zoom.ROLLBACK, opened=opened, focus=lambda _, title: titles.append(title)),
                  patch.object(zoom, "X", key),
                  patch.object(zoom, "running_digest", lambda pid: zoom.ROLLBACK["digest"](image)),
                  patch.object(zoom, "flag_pixels", pixels),
                  patch.object(zoom.time, "sleep"),
                  patch.object(zoom.time, "monotonic", side_effect=range(10000))):
                zoom.sequence(image, count, digest, row)
            self.assertEqual(titles, ["Blue - sine.blue - [modified]", "Blue - sine.blue"])
            return launches, row

    def test_seed_is_excluded_and_reset_survives_restart(self):
        launches, row = self.exercise(zoom.BATCH)
        self.assertEqual(launches, [100] + [110, 120, 130, 100] * 5)
        self.assertEqual(row["restarts"], 20)
        self.assertNotIn("activation", row["launches"][-1])

    def test_cli_uses_five_isolated_batches_and_stops_on_failure(self):
        def run(launcher, fixture, *, script, cache, after_marker):
            self.assertEqual(script, zoom.SCRIPT)
            self.assertTrue(cache.is_dir())
            self.assertEqual(fixture, zoom.WORKLOAD["FIXTURE"].read_bytes())
            count, digest = json.loads(after_marker)
            self.assertEqual(digest, zoom.ROLLBACK["digest"](launcher))
            return {"status": "ok", "restarts": count}

        with tempfile.TemporaryDirectory() as folder:
            binary = Path(folder) / "opt/blue-test/Blue"
            binary.parent.mkdir(parents=True)
            binary.write_bytes(b"fake")
            with (patch.object(zoom.signal, "signal"),
                  patch.object(zoom.sys, "platform", "linux"),
                  patch.object(zoom.sys, "argv", ["zoom", str(binary)]),
                  patch.dict(zoom.WORKLOAD, run=run),
                  redirect_stdout(io.StringIO()) as output):
                self.assertEqual(zoom.main(), 0)
                rows = [json.loads(line) for line in output.getvalue().splitlines()]
                self.assertEqual([r["offset"] for r in rows], [0, 20, 40, 60, 80])
                self.assertEqual(sum(r["restarts"] for r in rows), 100)
                zoom.WORKLOAD["run"] = lambda *a, **kw: {"status": "failed", "restarts": 0}
                self.assertEqual(zoom.main(), 1)
                self.assertEqual(len(output.getvalue().splitlines()), 6)

    def test_atomic_replacement_between_seed_and_restart_rejects_batch(self):
        with self.assertRaisesRegex(ValueError, "original candidate"):
            self.exercise(1, replace=True)

    def test_saved_file_does_not_mask_missing_visual_restore_or_quit_overwrite(self):
        with self.assertRaisesRegex(TimeoutError, "110% marker"):
            self.exercise(1, ignore_restore=True)
        with self.assertRaisesRegex(ValueError, "after Quit"):
            self.exercise(1, corrupt_exit=True)


if __name__ == "__main__":
    unittest.main()
