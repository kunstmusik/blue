"""Exercise first-edit measurement and cache isolation without starting Blue."""

from collections import Counter
import hashlib
import importlib.util
from itertools import count, pairwise, permutations
import json
import os
import shutil
from pathlib import Path
import unittest
from unittest.mock import Mock, patch
import xml.etree.ElementTree as ET

spec = importlib.util.spec_from_file_location(
    "first_edit", Path(__file__).with_name("linux-packaged-first-edit.py"))
driver = importlib.util.module_from_spec(spec)
spec.loader.exec_module(driver)
workload = driver.WORKLOAD


class FirstEditTests(unittest.TestCase):
    def test_balanced_positions_and_predecessors(self):
        orders = [driver.order(i) for i in range(1, 5)]
        for group in [*orders, *zip(*orders)]:
            self.assertCountEqual(group, driver.CONDITIONS)
        self.assertCountEqual([pair for block in orders for pair in pairwise(block)],
                              permutations(driver.CONDITIONS, 2))
        self.assertEqual(driver.order(5), orders[0])

    def test_fresh_launches_and_independent_copies_of_prime(self):
        paths = []

        def run(launcher, fixture, *, script, cache, after_marker, preserve_cache):
            paths.append(cache)
            shader = cache / "mesa_shader_cache/ab" / ("c" * 38)
            dispatch, crc, marked_crc, digest = json.loads(after_marker)
            condition = driver.order(1)[len(paths) - 2] if len(paths) > 1 else ("prime", "immediate")
            self.assertEqual((dispatch, crc, marked_crc, digest), (condition[1], 42, 99, "binary"))
            if condition[0] == "prewarmed":
                self.assertEqual(shader.read_bytes(), b"1")
            else:
                self.assertEqual(list(cache.iterdir()), [])
                shader.parent.mkdir(parents=True)
            shader.write_text(str(len(paths)))
            return {"status": "ok", "stage": "complete"}

        with patch.dict(workload, run=run):
            rows = list(driver.launches("/Blue", b"", "binary", 42, 99, 1))
        self.assertEqual([r["position"] for r in rows], list(range(5)))
        self.assertEqual(len(set(paths)), 5)
        self.assertFalse(any(path.exists() for path in paths))
        self.assertEqual(rows[0]["mesa_cache"], "prime")
        for row in rows:
            self.assertEqual(row["status"], "ok")
            if row["mesa_cache"] == "prewarmed":
                self.assertEqual(row["cache_before"], rows[0]["cache_after"])
            else:
                self.assertEqual(row["cache_before"]["cache_files"], 0)

    def test_failed_prime_stops_the_study_and_preserves_failure(self):
        def index_only(*args, cache, **kwargs):
            (cache / "index").write_bytes(b"index")
            return {"status": "ok"}

        for action, stage in [(index_only, "cache"), (RuntimeError("session"), "session"),
                              (lambda *a, **k: dict(status="failed", stage="undo"), "undo")]:
            with self.subTest(stage=stage), patch.dict(workload, run=Mock(side_effect=action)):
                row, = driver.launches("/Blue", b"", "binary", 42, 99, 1)
                self.assertEqual((row["status"], row["stage"]), ("failed", stage))
                self.assertFalse(workload["run"].call_args.kwargs["cache"].exists())

    def test_unconfirmed_group_retirement_preserves_cache(self):
        def unconfirmed(*args, cache, preserve_cache, **kwargs):
            self.addCleanup(shutil.rmtree, cache.parent)
            preserve_cache()
            raise RuntimeError("unconfirmed retirement")

        run = Mock(side_effect=unconfirmed)
        with patch.dict(workload, run=run), patch.object(driver.sys, "stderr"):
            row, = driver.launches("/Blue", b"", "binary", 42, 99, 1)
        self.assertEqual(row["status"], "failed")
        self.assertTrue(run.call_args.kwargs["cache"].is_dir())

    def test_blank_xvfb_is_not_a_valid_calibration(self):
        args = ["first-edit", "/opt/blue-beta/Blue", "--clean-crc32", "3920023786",
                "--marked-crc32", "2413311760"]
        with (patch.object(driver.sys, "argv", args), patch.object(driver.sys, "platform", "linux"),
              patch.object(driver.sys, "stderr"), self.assertRaises(SystemExit) as result):
            driver.main()
        self.assertEqual(result.exception.code, 2)

    def simulate(self, dispatch, *, missing=None, replaced=False, mismatch=None):
        project = ET.parse(workload["FIXTURE"])
        markers = ET.SubElement(project.getroot(), "markersList")
        markers.append(ET.fromstring('<marker name="Marker 1"><time type="BEATS">'
                                     '<csoundBeats>0</csoundBeats></time></marker>'))
        clean, blank, marked = (42, 0), (7, 0), (99, 44)
        frames = {
            None: [blank, blank, blank, clean, blank, clean, clean],
            "ctrl+m": [blank, marked, (99, 45), marked, marked],
            "ctrl+z": [marked, blank, blank, clean, clean],
            "ctrl+shift+z": [marked, marked, blank, marked, marked],
        }
        keys = []
        counts = Counter()

        def observe(pid, elapsed):
            key = keys[-1] if keys else None
            index = counts[key]
            counts[key] += 1
            if mismatch and key in ("ctrl+m", "ctrl+shift+z") and index < 4:
                frame = marked if mismatch[0] != marked[0] and index % 2 == 0 else mismatch
            elif key == missing and missing is not None:
                frame = blank
            elif mismatch and key in ("ctrl+m", "ctrl+shift+z"):
                frame = marked
            else:
                frame = frames.get(key, [blank])[index]
            return [elapsed(), elapsed(), 1, 2, *frame]

        def xdotool(action, *args, **kwargs):
            if action == "key":
                keys.append(args[0])
            if action != "getwindowname":
                return "42"
            key = keys[-1] if keys else None
            if key == "ctrl+shift+w":
                return "Blue"
            # Marker title arrives before the flag. Redo title arrives after.
            if key == "ctrl+m" or (key == "ctrl+shift+z" and counts[key] >= 3):
                return "Blue - sine.blue - [modified]"
            return "Blue - sine.blue"

        app = Mock(pid=42)
        app.poll.return_value = None
        app.wait.return_value = 0
        globals_ = workload["trial"].__globals__
        digest = hashlib.sha256(b"binary").hexdigest()
        request = json.dumps([dispatch, 42, 99, digest])
        with (patch.dict(globals_, xdotool=xdotool, tree_rss=lambda pid: (42, 1), observe=observe),
              patch.object(globals_["subprocess"], "Popen", return_value=app),
              patch.object(globals_["time"], "monotonic_ns", side_effect=count(0, 6_000_000_000)),
              patch.object(globals_["time"], "monotonic", side_effect=count()),
              patch.object(globals_["time"], "sleep"),
              patch.dict(os.environ, {"MESA_SHADER_CACHE_DIR": "cache"}),
              patch.object(Path, "samefile", return_value=True),
              patch.object(Path, "write_text") as write,
              patch.object(Path, "open"),
              patch.object(hashlib, "file_digest", create=True,
                           return_value=hashlib.sha256(b"replaced" if replaced else b"binary")),
              patch.object(ET, "parse", return_value=project)):
            driver.trial("/opt/blue-beta/Blue", request)
        return json.loads(write.call_args.args[0]), keys, counts

    def test_clean_crc_and_flag_pairs_are_independent_of_title_order(self):
        for dispatch in ("immediate", "settled"):
            row, keys, counts = self.simulate(dispatch)
            self.assertEqual(row["status"], "ok", row.get("error"))
            self.assertEqual(keys, ["ctrl+m", "ctrl+z", "ctrl+shift+z", "ctrl+s",
                                    "ctrl+shift+w", "ctrl+q"])
            self.assertEqual(counts[None], 7 if dispatch == "settled" else 1)
            self.assertEqual(counts["ctrl+m"], 5)
            self.assertEqual(counts["ctrl+z"], 5)
            self.assertEqual(counts["ctrl+shift+z"], 5)
            events = row["events_us"]
            if dispatch == "settled":
                self.assertLess(events["settled_confirmed"], events["marker_key"])
            self.assertLess(events["marker"], events["marker_first"])
            self.assertLess(events["redo_confirmed"], events["redo"])
            self.assertLess(events["redo"], events["redo_ready"])
            for stage, next_ in (("marker", "undo"), ("undo", "redo"), ("redo", "save")):
                self.assertLess(events[stage + "_key"], events[stage + "_first"])
                self.assertLess(events[stage + "_first"], events[stage + "_confirmed"])
                self.assertLess(events[stage + "_confirmed"], events[next_ + "_key"])

    def test_changing_crc_with_matching_count_cannot_confirm_marker_or_redo(self):
        for mismatch in ((98, 44), (99, 45)):
            with self.subTest(mismatch=mismatch):
                row, _, counts = self.simulate("immediate", mismatch=mismatch)
                self.assertEqual(row["status"], "ok", row.get("error"))
                self.assertEqual(counts["ctrl+m"], 6)
                self.assertEqual(counts["ctrl+shift+z"], 6)

    def test_blank_frames_and_replaced_binary_fail_closed(self):
        for key, stage in (("ctrl+m", "marker"), ("ctrl+z", "undo"), ("ctrl+shift+z", "redo")):
            row, keys, _ = self.simulate("settled", missing=key)
            self.assertEqual(keys[-1], key)
            self.assertEqual((row["status"], row["stage"]), ("failed", stage))
            self.assertIn("framebuffer", row["error"])
        row, _, _ = self.simulate("immediate", replaced=True)
        self.assertEqual((row["status"], row["stage"]), ("failed", "identity"))


if __name__ == "__main__":
    unittest.main()
