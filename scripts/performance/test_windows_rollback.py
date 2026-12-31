"""Check installer admission and order without executing a package."""

import importlib.util
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location(
    "windows", Path(__file__).with_name("windows-rollback.py"))
windows = importlib.util.module_from_spec(spec)
spec.loader.exec_module(windows)


class WindowsRollbackTests(unittest.TestCase):
    def setUp(self):
        self.source = dict(id=123, event="push", path=".github/workflows/develop.yml",
                           head_sha="a" * 40, head_branch="develop", conclusion="failure",
                           head_repository=dict(full_name="kunstmusik/blue"))
        self.job = dict(name="installers / windows-x64", conclusion="success")
        self.exe = dict(name="blue-windows-x64-3.0.0-beta.9-aaaaaaaaaaaa.exe",
                        id=456, expired=False, digest="sha256:" + "b" * 64)

    def test_distinguish_installer_from_overall_run(self):
        info = windows.candidate(self.source, [self.job], [self.exe])
        self.assertEqual(info["run_conclusion"], "failure")
        self.assertEqual(info["installer_conclusion"], "success")

    def test_only_verified_develop_installer(self):
        for change in [dict(event="pull_request"), dict(path="other.yml"), dict(head_branch="main"),
                       dict(head_repository=dict(full_name="fork/blue"))]:
            with self.assertRaises(ValueError):
                windows.candidate(self.source | change, [self.job], [self.exe])
        with self.assertRaises(ValueError):
            windows.candidate(self.source, [self.job | dict(conclusion="failure")], [self.exe])
        for artifacts in [[], [self.exe, self.exe], [self.exe | dict(expired=True)],
                          [self.exe | dict(digest=None)],
                          [self.exe | dict(name="blue-windows-x64-3.0.0-beta.9-bbbbbbbbbbbb.exe")]]:
            with self.assertRaises(ValueError):
                windows.candidate(self.source, [self.job], artifacts)

    @patch.object(windows.subprocess, "check_output")
    def test_reject_older_or_divergent_build_before_download(self, api):
        for status in ("identical", "behind", "diverged"):
            api.side_effect = map(json.dumps, [self.source, dict(jobs=[self.job]),
                                               dict(artifacts=[self.exe]), dict(status=status)])
            with self.assertRaisesRegex(ValueError, "descendant"):
                windows.select("123")

    @patch.object(windows.subprocess, "run")
    def test_preflight_both_before_install_and_verify_each(self, run):
        info = windows.candidate(self.source, [self.job], [self.exe])
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            programs = root / "Programs"
            first = root / "blue-windows-x64-3.0.0-beta.8.exe"
            second = root / info["name"]
            first.write_bytes(b"old")
            second.write_bytes(b"new")
            info["sha256"] = windows.PROBE["digest"](second)
            with self.assertRaisesRegex(ValueError, "wrong digest"):
                windows.install(root, info, programs)
            with patch.object(windows, "PREVIOUS_SHA256", windows.PROBE["digest"](first)):
                second.write_bytes(b"changed")
                with self.assertRaisesRegex(ValueError, "wrong digest"):
                    windows.install(root, info, programs)
                second.write_bytes(b"new")
                occupied = programs / "Blue Test"
                occupied.mkdir(parents=True)
                with self.assertRaisesRegex(ValueError, "fresh runner"):
                    windows.install(root, info, programs)
                run.assert_not_called()
                occupied.rmdir()
                paths = windows.install(root, info, programs)
            self.assertEqual(paths, [programs / "Blue Beta/3.0.0-beta.8/Blue.exe",
                                     programs / "Blue Test/3.0.0-beta.9-aaaaaaaaaaaa/Blue.exe"])
            commands = [call.args[0] for call in run.call_args_list]
            self.assertEqual(commands[::2], [[first, "/S"], [second, "/S"]])
            self.assertEqual([cmd[-2:] for cmd in commands[1::2]],
                             [[paths[0], "3.0.0-beta.8"], [paths[1], "3.0.0-beta.9"]])
