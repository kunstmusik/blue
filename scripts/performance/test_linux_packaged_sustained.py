"""Exercise the sustained edit protocol with simulated UI and XML responses."""

import importlib.util
from itertools import count
import json
import os
import signal
from types import SimpleNamespace
from pathlib import Path
import unittest
from unittest.mock import Mock, patch
import xml.etree.ElementTree as ET


spec = importlib.util.spec_from_file_location(
    "sustained", Path(__file__).with_name("linux-packaged-sustained.py")
)
driver = importlib.util.module_from_spec(spec)
spec.loader.exec_module(driver)


def project(marked):
    tree = ET.parse(driver.WORKLOAD["FIXTURE"])
    if marked:
        markers = ET.SubElement(tree.getroot(), "markersList")
        markers.append(ET.fromstring('<marker name="Marker 1"><time type="BEATS">'
                                     '<csoundBeats>0</csoundBeats></time></marker>'))
    return tree


class SustainedTests(unittest.TestCase):
    def test_branches_from_clean_savepoints_and_finishes_marked(self):
        marked, empty = project(True), project(False)
        sequence = []
        with patch.object(ET, "parse", side_effect=[marked, empty] * 19 + [marked, marked]) as parse:
            driver.edit_cycles(lambda *step: sequence.append(step), "clean", "dirty")
        cycle = [("ctrl+m", "dirty"), ("ctrl+z", "clean"), ("ctrl+shift+z", "dirty"),
                 ("ctrl+s", "clean"), ("ctrl+z", "dirty"), ("ctrl+s", "clean")]
        self.assertEqual([(key, title) for _, key, title in sequence], cycle * 19 + cycle[:4])
        self.assertEqual(len(set(name for name, _, _ in sequence)), len(sequence))
        self.assertEqual(parse.call_count, 40)  # 39 saves and a final reread

    def test_rejects_missing_marker_stale_save_and_score_loss(self):
        marked, empty, damaged = project(True), project(False), project(False)
        damaged.find("score").clear()
        for outputs in ([empty], [marked, marked], [marked, damaged]):
            with self.subTest(outputs=outputs), patch.object(ET, "parse", side_effect=outputs):
                with self.assertRaises(ValueError):
                    driver.edit_cycles(lambda *_: None, "clean", "dirty")

    def test_rejects_persistent_score_drift_and_last_marked_save(self):
        original = [project(True), project(False)]
        changed = [project(True), project(False)]
        for tree in changed:
            tree.find("score/soundObject/soundLayer").set("name", "Drift")
        for at in (2, 20):
            outputs = original * (at - 1) + changed * (20 - at) + [changed[0]]
            with self.subTest(cycle=at), patch.object(ET, "parse", side_effect=outputs):
                with self.assertRaisesRegex(ValueError, "Score changed"):
                    driver.edit_cycles(lambda *_: None, "clean", "dirty")

    def test_rejects_initial_phrase_retiming(self):
        for field in ("startTime", "subjectiveDuration"):
            initial = project(True)
            initial.find(f"score/soundObject/soundLayer/soundObject/{field}/csoundBeats").text = "1"
            with self.subTest(field=field), patch.object(ET, "parse", return_value=initial):
                with self.assertRaisesRegex(ValueError, "timing"):
                    driver.edit_cycles(lambda *_: None, "clean", "dirty")

    def test_private_trial_checks_the_binary_before_edits_and_validates_final_save(self):
        app = Mock(pid=42)
        app.poll.return_value = None
        app.wait.return_value = 0
        title = "Blue - sine.blue"
        marked, empty = project(True), project(False)
        presses = []

        def xdotool(action, *args, **kwargs):
            nonlocal title
            if action == "key":
                presses.append(args[0])
                if args[0] == "ctrl+shift+w":
                    title = "Blue"
                elif args[0] != "ctrl+q":
                    title = ("Blue - sine.blue" if title.endswith("[modified]")
                             else "Blue - sine.blue - [modified]")
            return title if action == "getwindowname" else "42"

        globals_ = driver.WORKLOAD["trial"].__globals__
        with (patch.dict(globals_, xdotool=xdotool, tree_rss=lambda pid: (42, 1)),
              patch.object(globals_["subprocess"], "Popen", return_value=app),
              patch.object(globals_["time"], "monotonic_ns", side_effect=count(0, 6_000_000_000)),
              patch.dict(globals_["os"].environ, {}, clear=True),
              patch.object(Path, "samefile", side_effect=[False, True]),
              patch.object(Path, "write_text") as write,
              patch.object(ET, "parse", side_effect=[marked, empty] * 19 + [marked, marked])):
            driver.trial("/opt/blue-test/Blue")
            self.assertIn("expected Blue binary", json.loads(write.call_args.args[0])["error"])
            self.assertEqual(presses, [])
            driver.trial("/opt/blue-test/Blue")
        row = json.loads(write.call_args.args[0])
        self.assertEqual(row["status"], "ok", row.get("error"))
        self.assertIn("cycle_20_save", row["events_us"])
        self.assertEqual(presses.count("ctrl+s"), 39)
        self.assertEqual(presses[-2:], ["ctrl+shift+w", "ctrl+q"])

    def test_successful_wrapper_with_a_live_helper_fails_before_reaping(self):
        globals_ = driver.WORKLOAD["run"].__globals__
        order = []
        session = Mock(pid=123)
        session.wait.side_effect = lambda **_: order.append("reap")

        def launch(*args, cwd, **kwargs):
            (cwd / "result.json").write_text('{"status":"ok","stage":"complete"}')
            return session

        def signal_group(pid, sig):
            self.assertEqual(pid, 123)
            order.append(sig)

        exit_info = SimpleNamespace(si_code=1, si_status=0)
        with (patch.object(globals_["subprocess"], "Popen", launch),
              patch.dict(os.environ, VK_DRIVER_FILES="fake"),
              patch.object(os, "waitid", return_value=exit_info, create=True),
              patch.object(os, "CLD_EXITED", 1, create=True),
              patch.object(os, "P_PID", 1, create=True),
              patch.object(os, "WNOWAIT", 1, create=True),
              patch.object(os, "killpg", signal_group, create=True),
              patch.dict(globals_, wait_for_group=Mock(side_effect=[[456], [456], []]),
                         mounted=lambda root: False)):
            row = driver.WORKLOAD["run"]("/AppRun", b"")
        self.assertEqual((row["status"], row["stage"]), ("failed", "cleanup"))
        self.assertIn("456", row["error"])
        self.assertEqual(order, [signal.SIGTERM, signal.SIGKILL, "reap"])

    def test_live_group_filter_excludes_other_groups_zombies_and_exits(self):
        members = driver.WORKLOAD["live_group_members"]
        entries = [Path("/proc") / str(pid) for pid in range(1, 6)]
        with (patch.object(Path, "iterdir", return_value=entries),
              patch.object(os, "getpgid", side_effect=[1, 1, 2, 1, 1], create=True),
              patch.object(Path, "read_bytes", side_effect=[
                  b"1 (wrapper) Z 0 1", b"2 (helper ) name) S 1 1",
                  FileNotFoundError(), b"5 (other) S 1 42"])):
            self.assertEqual(members(1), [2])

    def test_raw_samples_and_failed_sessions_survive(self):
        passed = {"status": "ok", "peak_sampled_kib": 300,
                  "rss": [[0, 100, 1, "open"], [1, 300, 2, None], [2, 200, 1, "retained"]]}
        failed = {"status": "failed", "stage": "cycle_03_save", "rss": [[0, 123, 1, "open"]]}
        with patch.dict(driver.WORKLOAD, run=lambda *args, **kwargs: passed):
            row = driver.run("/AppRun", b"")
            self.assertEqual((row["baseline_kib"], row["peak_sampled_kib"], row["retained_kib"]),
                             (100, 300, 200))
            self.assertEqual(len(row["rss"]), 3)
        with patch.dict(driver.WORKLOAD, run=lambda *args, **kwargs: failed):
            self.assertIs(driver.run("/AppRun", b""), failed)


if __name__ == "__main__":
    unittest.main()
