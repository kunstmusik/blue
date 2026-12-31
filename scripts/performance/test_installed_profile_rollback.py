"""Package rollback checks with disposable SQLite and no desktop or input."""

from contextlib import closing, redirect_stdout
import importlib.util
import io
import json
import os
from pathlib import Path, PureWindowsPath
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch

spec = importlib.util.spec_from_file_location(
    "rollback", Path(__file__).with_name("installed-profile-rollback.py"))
probe = importlib.util.module_from_spec(spec)
spec.loader.exec_module(probe)


class RollbackTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()

    def test_private_settings_library_and_environment(self):
        with patch.dict(os.environ, {"SystemRoot": r"C:\Windows", "HOME": "unsafe",
                                     "APPDATA": "unsafe", "BLUE_LIBRARY_LEGACY": "unsafe",
                                     "BLUE_VERIFY_USER_DATA_PATH": "unsafe",
                                     "BLUE_ENGINE": "unsafe", "PATH": "unsafe"}, clear=True):
            for system in ("win32", "darwin"):
                root = self.root / system
                env, config = probe.profile(root, system)
                self.assertNotIn("unsafe", env.values())
                self.assertNotIn("BLUE_ENGINE", env)
                for key in ("HOME", "TEMP", "TMPDIR", "BLUE_LIBRARY_LEGACY", "CSOUNDRC",
                            "BLUE_VERIFY_USER_DATA_PATH"):
                    self.assertTrue(Path(env[key]).resolve(strict=True).is_relative_to(root))
                self.assertEqual(config, Path(env["BLUE_VERIFY_USER_DATA_PATH"]))
                self.assertFalse(any(config.iterdir()))
                if system == "win32":
                    self.assertEqual(config, Path(env["APPDATA"]) / "Blue")
                    self.assertEqual(env["USERPROFILE"], env["HOME"])
                    self.assertEqual(env["PATH"], r"C:\Windows\System32")
                    self.assertTrue(Path(env["LOCALAPPDATA"]).is_relative_to(root))
                else:
                    self.assertEqual(config, Path(env["HOME"]) / "Library/Application Support/Blue")
                    self.assertEqual(env["CFFIXED_USER_HOME"], env["HOME"])

    def test_native_recent_project_identity(self):
        path = PureWindowsPath(r"C:\Blue project\音楽.blue")
        raw = (r"\\?" + "\\" + str(path)).encode("utf-16-le")
        data = b"blue-recent-projects-windows-v1\n\x01" + len(raw).to_bytes(4, "little") + raw
        self.assertTrue(probe.recent(data, path, "win32"))
        self.assertFalse(probe.recent(data, path.with_name("old.blue"), "win32"))
        with self.assertRaises(ValueError):
            probe.recent(data[:-1], path, "win32")
        with self.assertRaisesRegex(ValueError, "header"):
            probe.recent(data, path, "darwin")

    def test_read_lease_only_after_startup(self):
        lease = self.root / (probe.DB + ".lease.sqlite")
        startup = self.root / (probe.DB + ".startup.sqlite")
        with closing(sqlite3.connect(lease)) as reader, closing(sqlite3.connect(startup)) as writer:
            self.assertTrue(probe.idle(self.root))
            self.assertFalse(probe.leased(self.root))
            writer.execute("begin immediate")
            reader.execute("begin")
            reader.execute("select count(*) from sqlite_schema").fetchone()
            self.assertFalse(probe.leased(self.root))
            self.assertFalse(probe.idle(self.root))
            writer.rollback()
            self.assertTrue(probe.leased(self.root))
            reader.rollback()
            self.assertFalse(probe.leased(self.root))
            self.assertTrue(probe.idle(self.root))

    def test_failed_startup_cannot_release_both_locks_between_observations(self):
        lease = self.root / (probe.DB + ".lease.sqlite")
        startup = self.root / (probe.DB + ".startup.sqlite")
        busy = probe.busy
        with closing(sqlite3.connect(lease)) as reader, closing(sqlite3.connect(startup)) as writer:
            writer.execute("begin immediate")
            reader.execute("begin")
            reader.execute("select count(*) from sqlite_schema").fetchone()

            def release_after_observation(path, transaction):
                blocked = busy(path, transaction)
                if path == lease:
                    reader.rollback()
                    writer.rollback()
                return blocked

            with patch.object(probe, "busy", side_effect=release_after_observation):
                self.assertFalse(probe.leased(self.root))

            writer.rollback()

            def check_simultaneous(path, transaction):
                self.assertTrue(busy(startup, "BEGIN IMMEDIATE"))
                return busy(path, transaction)

            with patch.object(probe, "busy", side_effect=check_simultaneous):
                self.assertTrue(probe.leased(self.root))
            self.assertFalse(busy(startup, "BEGIN IMMEDIATE"))

    def test_failed_launch_stops_only_owned_child_and_rejects_stale_recents(self):
        config = self.root / "config"
        config.mkdir()
        project = self.root / "project.blue"
        child = Mock()
        child.poll.return_value = None
        with (patch.object(probe.subprocess, "Popen", return_value=child) as start,
              patch.dict(probe.LINUX, wait=Mock(side_effect=TimeoutError("startup")))):
            with self.assertRaises(TimeoutError):
                probe.launch("Blue", {}, config, project, self.root / "log", "darwin")
            child.kill.assert_called_once()
            child.wait.assert_called_once()
            data = os.fsencode(project)
            (config / "recent-projects").write_bytes(
                b"blue-recent-projects-unix-v1\n\x01" + len(data).to_bytes(4, "little") + data)
            with self.assertRaisesRegex(ValueError, "stale"):
                probe.launch("Blue", {}, config, project, self.root / "log2", "darwin")
            start.assert_called_once()

    def test_windows_launch_uses_direct_argv_and_abrupt_owned_stop(self):
        binary = self.root / "Blue.exe"
        binary.touch()
        project = self.root / "Music space" / "test.blue"
        with patch.dict(os.environ, {"SystemRoot": r"C:\Windows"}):
            env, config = probe.profile(self.root / "test", "win32")
        app = Mock(pid=77)
        app.poll.side_effect = [None, 1]
        app.wait.return_value = 1

        def started(args, **kwargs):
            self.assertEqual(args, [binary, "--edit-project", "--audio-root", project.parent, project])
            self.assertEqual(kwargs["env"], env)
            self.assertEqual(kwargs["cwd"], project.parent)
            self.assertNotIn("shell", kwargs)
            raw = str(project).encode("utf-16-le")
            (config / "recent-projects").write_bytes(
                b"blue-recent-projects-windows-v1\n\x01" + len(raw).to_bytes(4, "little") + raw)
            return app

        with (patch.object(probe.subprocess, "Popen", side_effect=started),
              patch.dict(probe.LINUX, migration_complete=lambda _: True),
              patch.object(probe, "leased", return_value=True)):
            result = probe.launch(binary, env, config, project, self.root / "win.log", "win32")
        self.assertEqual(result, dict(pid=77, exit=1, stop="abrupt"))
        app.terminate.assert_called_once()
        app.wait.assert_called_once_with(timeout=10)
        app.kill.assert_not_called()

    def test_windows_waits_for_publication_before_opening_settings(self):
        config = self.root / "Blue"
        config.mkdir()
        recents = config / "recent-projects"
        project = self.root / "candidate.blue"
        old = str(self.root / "previous.blue").encode("utf-16-le")
        new = str(project).encode("utf-16-le")
        header = b"blue-recent-projects-windows-v1\n"
        entry = len(old).to_bytes(4, "little") + old
        recents.write_bytes(header + b"\x01" + entry)
        app = Mock(pid=71)
        app.poll.side_effect = [None, 1]
        app.wait.return_value = 1
        checks = []

        def wait(child, condition, label):
            checks.append(label)
            if len(checks) == 1:
                with patch.object(Path, "read_bytes", side_effect=AssertionError("reader raced rename")):
                    self.assertFalse(condition())
                recents.write_bytes(header + b"\x02" + len(new).to_bytes(4, "little") + new + entry)
            self.assertTrue(condition())

        leased = Mock(return_value=True)

        def migrated(path):
            leased.assert_called_once_with(config)
            return True

        with (patch.object(probe.subprocess, "Popen", return_value=app),
              patch.dict(probe.LINUX, wait=wait, migration_complete=migrated),
              patch.object(probe, "leased", leased)):
            probe.launch("Blue.exe", {}, config, project, self.root / "windows.log", "win32")
        self.assertEqual(len(checks), 2)

    def test_journal_and_main_only_control_diverge(self):
        self.exercise_journal(abrupt=False)

    def test_abrupt_exit_leaves_schema_in_wal_before_synthetic_edit(self):
        self.exercise_journal(abrupt=True)

    def exercise_journal(self, abrupt):
        config = self.root / "Blue"
        config.mkdir()
        db = config / probe.DB
        schema = """
                pragma journal_mode=wal;
                pragma user_version=2;
                create table library_nodes(id,library_type,node_kind,parent,name,key,pos,v,t,u,d);
                insert into library_nodes values (1,'instrument','root',null,'','',0,1,0,0,null);
                create table library_store_state(singleton_id,content_revision,updated_at);
                insert into library_store_state values (1,0,0);
            """
        if abrupt:
            subprocess.run([sys.executable, "-I", "-c", """
import os, sqlite3, sys
db = sqlite3.connect(sys.argv[1])
db.executescript(sys.argv[2])
os._exit(0)
""", db, schema], check=True, timeout=10)
            before = self.root / "before.sqlite"
            shutil.copyfile(db, before)
            with self.assertRaisesRegex(sqlite3.OperationalError, "no such table"):
                probe.LINUX["rows"](before)
            with closing(sqlite3.connect(db.as_uri() + "?mode=ro", uri=True)) as reader:
                reader.execute("begin")
                reader.execute("select * from library_nodes").fetchall()
                with self.assertRaisesRegex(ValueError, "checkpoint failed"):
                    probe.journal(config, self.root / "blocked")
        else:
            with closing(sqlite3.connect(db)) as conn:
                conn.executescript(schema)
        backup = self.root / "journal"
        self.assertGreater(probe.journal(config, backup), 32)
        bare = self.root / "control.sqlite"
        shutil.copyfile(backup / probe.DB, bare)
        self.assertEqual(len(probe.LINUX["rows"](bare)), 1)
        rows = probe.LINUX["rows"](backup / probe.DB)
        self.assertEqual([r[4] for r in rows], ["", "Candidate"])

    def test_failed_trial_retains_stage_and_logs_and_refuses_duplicate_builds(self):
        paths = []
        for name in ("old", "new"):
            binary = self.root / name / "Blue.exe"
            binary.parent.mkdir()
            binary.write_bytes(b"old")
            paths.append(str(binary))
        trial = self.root / "trial"
        trial.mkdir()

        def fail(root, old, current, row, system):
            (root / "previous.log").write_text("failed")
            row["stage"] = "previous"
            raise ValueError("failed")

        output = io.StringIO()
        with (patch.object(probe.sys, "platform", "win32"),
              patch.object(probe.sys, "argv", ["probe", *paths]),
              patch.object(probe.signal, "signal"),
              patch.object(probe.tempfile, "mkdtemp", return_value=str(trial)),
              patch.object(probe, "trial", side_effect=fail),
              redirect_stdout(output)):
            with self.assertRaisesRegex(ValueError, "distinct"):
                probe.main()
            binary.write_bytes(b"new")
            self.assertEqual(probe.main(), 1)
        row = json.loads(output.getvalue())
        self.assertEqual(row["stage"], "previous")
        self.assertEqual(row["status"], "failed")
        self.assertEqual(Path(row["retained"]), trial)
        self.assertTrue((trial / "previous.log").exists())


if __name__ == "__main__":
    unittest.main()
