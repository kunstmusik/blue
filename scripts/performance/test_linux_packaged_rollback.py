"""Exercise rollback evidence checks without a display or installed application."""

from contextlib import closing
import json
from pathlib import Path
import runpy
import sqlite3
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch


driver = runpy.run_path(str(Path(__file__).with_name("linux-packaged-rollback.py")))


class ProjectTitleTests(unittest.TestCase):
    def test_only_rollback_target_can_display_a_legacy_title(self):
        check = driver["focus_project"]
        app = SimpleNamespace(pid=42)
        project = Path("folder/Study copy.blue")
        titles = ((False, "Blue - Study copy.blue", "Study copy.blue  —  Blue"),
                  (True, "Blue - Study copy.blue - [modified]", "Study copy.blue *  —  Blue"))
        for modified, title, legacy in titles:
            for previous, observed, matches in ((False, title, True), (False, legacy, False),
                                                (True, title, True), (True, legacy, True),
                                                (True, legacy + " ", False)):
                calls = []

                def wait(_, condition, label):
                    self.assertEqual(bool(condition()), matches, label)

                def xdotool(action, *args, **kwargs):
                    calls.append(action)
                    return "12" if action == "search" else observed

                with (self.subTest(observed=observed, previous=previous),
                      patch.dict(check.__globals__, wait=wait, X=xdotool)):
                    check(app, project, modified=modified, previous=previous)
                    self.assertEqual("windowfocus" in calls, matches)


class MigrationTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        self.path = self.root / driver["DB"]
        self.state = self.root / "blue-libraries-state.json"
        self.complete = dict(version=1, legacyMigrationState="completed",
                             attemptStatus="idle", lastResultKind="complete",
                             lastImportBatchId="batch")

    def test_database_present_before_startup_completes(self):
        ready = driver["ready_handles"]
        lease = self.root / (driver["DB"] + ".lease.sqlite")
        startup = self.root / (driver["DB"] + ".startup.sqlite")
        self.assertFalse(ready(self.root, {self.path, lease, startup}))
        self.assertFalse(ready(self.root, {self.path}))
        self.assertTrue(ready(self.root, {self.path, lease}))
        self.state.write_text(json.dumps(dict(self.complete, attemptStatus="inProgress")))
        self.assertFalse(driver["migration_complete"](self.root))
        self.state.write_text(json.dumps(self.complete))
        self.assertTrue(driver["migration_complete"](self.root))

    def test_preserve_one_unsupported_payload_and_its_batch(self):
        self.state.write_text(json.dumps(self.complete))
        read = driver["migrated_snapshot"]
        with closing(sqlite3.connect(self.path, isolation_level=None)) as db:
            db.executescript("""
                create table import_batches(id, mode, status);
                insert into import_batches values ('batch','automatic','completed');
                create table library_nodes(id, library_type, node_kind, parent_id, display_name);
                insert into library_nodes values
                    (1,'instrument','root',null,''), (2,'udo','root',null,''),
                    (3,'effect','root',null,''), (4,'soundObject','root',null,''),
                    (5,'instrument','folder',1,'Archive'), (6,'instrument','item',5,'Legacy');
                create table library_item_payloads(node_id, support_status, payload_xml);
            """)
            with self.assertRaisesRegex(ValueError, "payload"):
                read(self.root)
            db.execute("insert into library_item_payloads values (6, 'unsupported', ?)",
                       (driver["LEGACY_ITEM"],))
            self.assertEqual(read(self.root), read(self.root))
            db.execute("insert into import_batches values ('twice','automatic','completed')")
            with self.assertRaisesRegex(ValueError, "one automatic"):
                read(self.root)
