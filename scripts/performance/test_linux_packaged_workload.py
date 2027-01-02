"""Validate Linux package sampling without launching a display or running Blue."""

import importlib.util
from itertools import count
from pathlib import Path
import os
import struct
import tempfile
import unittest
from unittest.mock import Mock, patch
import xml.etree.ElementTree as ET


spec = importlib.util.spec_from_file_location(
    "workload", Path(__file__).with_name("linux-packaged-workload.py")
)
driver = importlib.util.module_from_spec(spec)
spec.loader.exec_module(driver)


class LinuxWorkloadTests(unittest.TestCase):
    def test_packaged_executable_identity(self):
        for root in (Path("/"), Path("/isolated dpkg root")):
            for name in ("blue-test", "blue-beta"):
                binary = root / "opt" / name / "Blue"
                self.assertEqual(driver.executable(binary), binary)
        for other in ("opt/blue-test/Blue", "opt/blue-beta/Blue", "/opt/blue/Blue",
                      "/opt/blue-beta-extra/Blue", "/blue-beta/Blue", "/target/Blue", "/AppDir/app"):
            with self.subTest(path=other), self.assertRaises(ValueError):
                driver.executable(Path(other))

    @unittest.skipIf(os.name == "nt", "requires Unix execute bits")
    def test_extracted_appimage_requires_one_executable_payload(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            launcher = root / "AppRun"
            launcher.touch()
            with self.assertRaises(ValueError):
                driver.executable(launcher)
            for name in ("blue-test", "blue-beta"):
                binary = root / name / "Blue"
                binary.parent.mkdir()
                binary.touch()
                with self.assertRaises(ValueError):
                    driver.executable(launcher)
                binary.chmod(0o755)
                self.assertEqual(driver.executable(launcher), binary)
                binary.unlink()
                binary.parent.rmdir()
            for name in ("blue-test", "blue-beta"):
                binary = root / name / "Blue"
                binary.parent.mkdir()
                binary.touch(mode=0o755)
            with self.assertRaises(ValueError):
                driver.executable(launcher)

    @unittest.skipIf(os.name == "nt", "requires Unix symbolic links")
    def test_appimage_rejects_redirected_payload(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            payload = root / "blue-beta"
            other = root / "other"
            other.mkdir()
            (other / "Blue").touch(mode=0o755)
            payload.symlink_to(other, target_is_directory=True)
            with self.assertRaises(ValueError):
                driver.executable(root / "AppRun")
            payload.unlink()
            payload.mkdir()
            (payload / "Blue").symlink_to(other / "Blue")
            with self.assertRaises(ValueError):
                driver.executable(root / "AppRun")

    def test_samples_count_aligned_marker_pixels_only(self):
        header = [160, 7, 2, 24, 1200, 900, 0, 0, 32, 0, 32, 32, 4800, 4,
                  0xff0000, 0xff00, 0xff, 8, 256, 256, 1200, 900, 0, 0, 0]
        data = bytearray(struct.pack(">25I", *header)) + bytearray(60 + 12 * 256 + 4800 * 900)
        flag = b"\x8a\xd6\xff"
        data[160:163] = flag  # color map
        data[3233:3236] = flag  # spans color and padding
        blank, pixels = driver.framebuffer(data)
        self.assertEqual(pixels, 0)
        data[-4:-1] = flag
        marked, pixels = driver.framebuffer(data)
        self.assertNotEqual(blank, marked)
        self.assertEqual(pixels, 1)
        with self.assertRaisesRegex(ValueError, "incomplete"):
            driver.framebuffer(data[:-1])
        for index, value in ((6, 1), (7, 1), (13, 5), (14, 0xff), (15, 0xff), (16, 0xff0000)):
            with self.subTest(index=index), self.assertRaisesRegex(ValueError, "format"):
                struct.pack_into(">I", data, index * 4, value)
                driver.framebuffer(data)
            struct.pack_into(">I", data, index * 4, header[index])

    def test_process_and_thread_stat_counters(self):
        self.assertEqual(driver.cpu_ticks("42 (Blue ) ) S 1 2 3 4 5 6 7 8 9 10 11 12 13"), 23)

    def test_window_name_keeps_whitespace_inside_the_output_line(self):
        result = driver.subprocess.CompletedProcess([], 0, " Blue - sine.blue \n", "")
        with patch.object(driver.subprocess, "run", return_value=result):
            self.assertEqual(driver.xdotool("getwindowname", "42"), " Blue - sine.blue ")

    def test_fresh_cache_for_each_pair_and_no_other_shared_profile(self):
        caches = []

        def run(launcher, fixture, *, cache, after_marker):
            self.assertEqual(after_marker, "save")
            caches.append(cache)
            sample = cache / "mesa_shader_cache" / "ab" / ("c" * 38)
            sample.parent.mkdir(parents=True, exist_ok=True)
            self.assertEqual(sample.exists(), len(caches) % 2 == 0)
            sample.write_bytes(b"cache")
            return {"status": "ok"}

        with patch.object(driver, "run", run):
            for _ in range(2):
                rows = list(driver.trials("/AppRun", b"", "save", True))
                self.assertEqual([row["mesa_cache"] for row in rows], ["empty", "reused"])
                self.assertEqual([row["cache_bytes_after"] for row in rows], [5, 5])
                self.assertFalse(caches[-1].exists())
        self.assertNotEqual(caches[0], caches[2])

    def test_cache_index_alone_does_not_prime_a_pair(self):
        def run(*args, cache, **kwargs):
            folder = cache / "mesa_shader_cache"
            folder.mkdir()
            (folder / "index").write_bytes(b"index")
            return {"status": "ok"}

        with patch.object(driver, "run", run):
            row, = driver.trials("/AppRun", b"", "undo", True)
            self.assertEqual((row["stage"], row["status"]), ("cache", "failed"))
            self.assertEqual((row["cache_files_after"], row["shader_files_after"]), (1, 0))

    def test_failed_priming_is_retained_and_never_reused(self):
        for outcome, stage in ((RuntimeError("session"), "session"), ({"status": "ok"}, "cache")):
            with self.subTest(stage=stage), patch.object(driver, "run", side_effect=[outcome]) as run:
                rows = list(driver.trials("/AppRun", b"", "undo", True))
                self.assertEqual(len(rows), 1)
                self.assertEqual((rows[0]["stage"], rows[0]["status"]), (stage, "failed"))
                self.assertFalse(run.call_args.kwargs["cache"].exists())

    def test_first_command_and_saved_state(self):
        project = ET.parse(driver.FIXTURE)
        markers = project.getroot().find("markersList")
        if markers is None:
            markers = ET.SubElement(project.getroot(), "markersList")
        markers.append(ET.fromstring('<marker name="Marker 1"><time type="BEATS">'
                                     '<csoundBeats>0</csoundBeats></time></marker>'))
        for command, keys in (("undo", ["ctrl+z", "ctrl+shift+z"]), ("save", [])):
            with self.subTest(command=command):
                pressed = []
                title = "Blue - sine.blue"

                def xdotool(action, *args, **kwargs):
                    nonlocal title
                    if action == "key":
                        pressed.append(args[0])
                        title = {
                            "ctrl+m": "Blue - sine.blue - [modified]",
                            "ctrl+shift+z": "Blue - sine.blue - [modified]",
                            "ctrl+shift+w": "Blue",
                        }.get(args[0], "Blue - sine.blue")
                    return title if action == "getwindowname" else "42"

                app = Mock(pid=42)
                app.poll.return_value = None
                app.wait.return_value = 0
                row = {}
                with (patch.object(driver, "xdotool", xdotool),
                      patch.object(driver, "tree_rss", return_value=(42, 1)),
                      patch.object(Path, "samefile", return_value=True),
                      patch.object(ET, "parse", return_value=project) as parse,
                      patch.object(driver.time, "monotonic_ns", side_effect=count(0, 6_000_000_000))):
                    driver.measure(app, 0, row, Path("/opt/blue-test/Blue"), command)
                self.assertEqual(row["stage"], "complete")
                self.assertEqual(pressed, ["ctrl+m", *keys, "ctrl+s", "ctrl+shift+w", "ctrl+q"])
                parse.assert_called_once_with("sine.blue")
        markers[0].set("name", "other")
        with self.assertRaisesRegex(ValueError, "Marker 1"):
            driver.verify_save(project.getroot())


if __name__ == "__main__":
    unittest.main()
