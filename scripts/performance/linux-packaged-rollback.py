"""Exercise two installed Blue binaries or extracted AppImages on a disposable Linux test host.

python3 scripts/performance/linux-packaged-rollback.py /old/opt/blue-test/Blue /new/opt/blue-beta/Blue
Requires the same X11 tools and software Vulkan environment as linux-packaged-workload.
Folder writes are synthetic. Recovery reopens a copy of verified XML, bypassing the picker.
"""

from contextlib import closing, contextmanager
import hashlib
import json
import os
from pathlib import Path
import runpy
import shutil
import signal
import sqlite3
import subprocess
import sys
import time
import wave
import xml.etree.ElementTree as ET

SCRIPT = Path(__file__).resolve()
WORKLOAD = runpy.run_path(str(SCRIPT.with_name("linux-packaged-workload.py")))
X = WORKLOAD["xdotool"]
DB = "blue_libraries.sqlite"
STUDY = "3714d0da65fa3d98469181c953836308c18520992209e9323ba305eca49f3b73"


def require(condition, message):
    if not condition:
        raise ValueError(message)


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def manifest(root):
    return {str(p.relative_to(root)): digest(p) for p in sorted(root.rglob("*")) if p.is_file()}


def wait(app, condition, label):
    deadline = time.monotonic() + 15
    while not condition():
        require(app.poll() is None, f"Blue exited during {label}: {app.returncode}")
        if time.monotonic() >= deadline:
            raise TimeoutError(label)
        time.sleep(0.05)


def focus(app, *titles):
    def visible():
        ids = X("search", "--onlyvisible", "--pid", str(app.pid), search=True).split()
        if len(ids) == 1 and X("getwindowname", ids[0]) in titles:
            X("windowfocus", "--sync", ids[0])
            return True

    wait(app, visible, f"waiting for {' or '.join(titles)}")


def focus_project(app, project, *, modified=False, previous=False):
    title = WORKLOAD["project_title"](project.name, modified=modified)
    if previous:
        # The rollback target may predate the title change.
        marker = " *" if modified else ""
        focus(app, title, f"{project.name}{marker}  —  Blue")
    else:
        focus(app, title)


def profile(name, backup=None):
    root = Path.cwd() / name
    root.mkdir()
    env = WORKLOAD["environment"](root)
    for key in ("DISPLAY", "XAUTHORITY", "DBUS_SESSION_BUS_ADDRESS"):
        env[key] = os.environ[key]
    config = Path(env["BLUE_VERIFY_USER_DATA_PATH"])
    if backup:
        shutil.copytree(backup, config, dirs_exist_ok=True)
    return env, config


@contextmanager
def opened(launcher, env, project, media=False, *, previous=False):
    args = [launcher, "--edit-project"]
    if media:
        args.extend(["--audio-root", project.parent])
    app = subprocess.Popen([*args, project], cwd=project.parent, env=env, stdin=subprocess.DEVNULL)
    try:
        focus_project(app, project, previous=previous)
        require(Path(f"/proc/{app.pid}/exe").samefile(WORKLOAD["executable"](launcher)),
                "unexpected executable")
        yield app
        if not media:
            X("key", "ctrl+q")
            require(app.wait(timeout=12) == 0, "unclean Quit")
    finally:
        if app.poll() is None:
            app.terminate()
            try:
                app.wait(timeout=3)
            except subprocess.TimeoutExpired:
                app.kill()
                app.wait(timeout=3)


def recovery(old, current, row):
    env, config = profile("crash")
    folder = Path.cwd() / "media"
    folder.mkdir()
    source = folder / "source.wav"
    with wave.open(str(source), "wb") as audio:
        audio.setparams((2, 2, 48000, 0, "NONE", ""))
        audio.writeframes(b"\x01\x00\xff\xff" * 48000)
    study = WORKLOAD["FIXTURE"].with_name("exchange-study.blue")
    require(digest(study) == STUDY, "unexpected media fixture")
    project = folder / "study.blue"
    original = ET.parse("sine.blue")
    original.find("score").append(ET.parse(study).find("score/trackLayerGroup"))
    original.write(project, encoding="utf-8")
    initial = manifest(folder)
    private = config / "Recovery"
    sibling = folder / "study.blue~"
    with opened(current, env, project, media=True) as app:
        X("key", "ctrl+m")
        focus_project(app, project, modified=True)
        wait(app, lambda: sibling.is_file() and any(private.glob("blue-recovery-*.snapshot")),
             "private and sibling autosaves")
        snapshot, = private.glob("blue-recovery-*.snapshot")
        data = snapshot.read_bytes()
        header, xml = data[64:].split(b"\n", 1)
        meta = json.loads(header)
        require(hashlib.sha256(data[64:]).hexdigest().encode() == data[:64]
                and meta["session"] == snapshot.stem and meta["version"] == 1
                and bytes(meta["unix"]) == os.fsencode(project) and xml == sibling.read_bytes(),
                "snapshot identity, checksum or sibling mismatch")
        saved = ET.fromstring(xml)
        WORKLOAD["verify_save"](saved)
        require(saved.findtext("score/trackLayerGroup/tracks/track/audioClip/audioFile")
                == source.name, "lost audio reference")
        app.kill()
        require(app.wait(timeout=5) == -signal.SIGKILL, "expected abrupt exit")
    require(snapshot.read_bytes() == data and sibling.read_bytes() == xml, "lost crash files")
    crash = manifest(folder)
    require(crash == {**initial, sibling.name: hashlib.sha256(xml).hexdigest()},
            "unexpected project or media change")
    restored = Path.cwd() / "recovered"
    restored.mkdir()
    copy = restored / "recovered.blue"
    shutil.copyfile(sibling, copy)
    shutil.copyfile(source, restored / source.name)
    env, _ = profile("previous")
    with opened(old, env, copy, media=True, previous=True) as app:
        # Prove the previous client accepted edits, then return to the savepoint.
        X("key", "ctrl+m")
        focus_project(app, copy, modified=True, previous=True)
        X("key", "ctrl+z")
        focus_project(app, copy, previous=True)
        X("key", "ctrl+q")
        require(app.wait(timeout=12) == 0, "recovered project Quit")
    require(manifest(folder) == crash and snapshot.read_bytes() == data
            and copy.read_bytes() == xml and digest(restored / source.name) == initial[source.name],
            "reopen changed preserved data")
    row.update(crash=crash, snapshot=digest(snapshot), recovered=manifest(restored))


def zoom(app, config, percent, key="ctrl+shift+equal"):
    X("key", key)
    path = config / "zoom-percent"
    wait(app, lambda: path.exists() and path.read_text().strip() == str(percent),
         f"zoom to {percent}%")


def ready_handles(config, handles):
    # The startup coordinator opens before migration and drops only once
    # the live repository holds the lifetime lease.
    return (config / DB in handles and config / (DB + ".lease.sqlite") in handles
            and config / (DB + ".startup.sqlite") not in handles)


def database_open(app, config):
    def ready():
        handles = {fd.resolve() for fd in Path(f"/proc/{app.pid}/fd").iterdir()}
        return ready_handles(config, handles)
    wait(app, ready, "Libraries startup and lifetime lease")


def rows(path):
    with closing(sqlite3.connect(path.as_uri() + "?mode=ro", uri=True)) as db:
        require(db.execute("pragma integrity_check").fetchall() == [("ok",)]
                and not db.execute("pragma foreign_key_check").fetchall(), "invalid library")
        return db.execute("select * from library_nodes order by id").fetchall()


def add_folder(path, name, position):
    # Write only in the generated SQLite v2 profile, never in a user's library.
    with closing(sqlite3.connect(path.as_uri() + "?mode=rw", uri=True)) as db, db:
        require(db.execute("pragma user_version").fetchone() == (2,)
                and db.execute("pragma journal_mode").fetchone() == ("wal",), "expected WAL v2")
        db.execute("pragma foreign_keys=on")
        root, = db.execute("select id from library_nodes where node_kind='root' "
                           "and library_type='instrument'").fetchall()
        stamp = "2026-01-01T00:00:00.000Z"
        db.execute("insert into library_nodes values (?, 'instrument', 'folder', ?, ?, ?, "
                   "?, 1, ?, ?, null)", (f"20000000-0000-4000-8000-{position:012d}",
                                         root[0], name, name, position, stamp, stamp))
        db.execute("update library_store_state set content_revision=content_revision+1, "
                   "updated_at=? where singleton_id=1", (stamp,))


LEGACY_ITEM = ('<instrument type="blue.orchestra.UnknownFutureInstrument">'
               '<name>Legacy</name><custom attr="1">raw</custom></instrument>')


def migration_complete(config):
    state = config / "blue-libraries-state.json"
    if not state.is_file():
        return False
    data = json.loads(state.read_text())
    return (data["version"] == 1 and data["legacyMigrationState"] == "completed"
            and data["attemptStatus"] == "idle" and data["lastResultKind"] == "complete"
            and data.get("lastError") is None)


def migrated_snapshot(config):
    require(migration_complete(config), "migration did not complete")
    state = json.loads((config / "blue-libraries-state.json").read_text())
    path = config / DB
    nodes = rows(path)
    with closing(sqlite3.connect(path.as_uri() + "?mode=ro", uri=True)) as db:
        batches = db.execute("select id, mode, status from import_batches").fetchall()
        require(batches == [(state["lastImportBatchId"], "automatic", "completed")],
                "expected one automatic import")
        payloads = db.execute("select node_id, support_status, payload_xml "
                              "from library_item_payloads").fetchall()
    folders = [n for n in nodes if n[1:3] == ("instrument", "folder") and n[4] == "Archive"]
    items = [n for n in nodes if n[1:3] == ("instrument", "item") and n[4] == "Legacy"]
    require(len(nodes) == 6 and len(folders) == len(items) == 1
            and items[0][3] == folders[0][0]
            and payloads == [(items[0][0], "unsupported", LEGACY_ITEM)],
            "missing or changed legacy payload")
    return nodes, batches, payloads


def migration(old, current, project, layout, row):
    env, config = profile("migration")
    shutil.copyfile(layout, config / layout.name)
    legacy = Path(env["BLUE_LIBRARY_LEGACY"])
    (legacy / "userInstrumentLibrary.xml").write_text(
        '<instrumentLibrary><instrumentCategory categoryName="Root" isRoot="true">'
        '<instrumentCategory categoryName="Archive" isRoot="false">'
        + LEGACY_ITEM + '</instrumentCategory></instrumentCategory></instrumentLibrary>')
    before = manifest(legacy)
    snapshots = []
    for launcher, previous in ((current, False), (old, True), (current, False)):
        with opened(launcher, env, project, previous=previous) as app:
            database_open(app, config)
            wait(app, lambda: migration_complete(config), "completed migration")
        snapshots.append(migrated_snapshot(config))
        require(manifest(legacy) == before, "changed legacy source")
    require(snapshots[0] == snapshots[1] == snapshots[2], "migration changed on rollback")
    row.update(migration_opens=len(snapshots), migration_batches=len(snapshots[0][1]),
               legacy_source=before)


def library(old, current, row):
    project = Path.cwd() / "sine.blue"
    env, config = profile("library")
    layout = config / "workbench-project.json"
    with opened(old, env, project, previous=True) as app:
        X("key", "F4")
        wait(app, layout.is_file, "project layout")
        zoom(app, config, 110)
    # Replace the revealed Project SoundObjects tab with Libraries. Its
    # visibility is checked independently by observing Blue's SQLite handle.
    saved = json.loads(layout.read_text())
    require(saved["version"] == 1, "unknown layout version")
    regions = saved["layout"]["regions"]
    right = [region for region in regions if region["edge"] == "right"]
    require(len(right) == 1 and right[0]["open"] is True and right[0]["tree"] == {
        "kind": "tabs", "panels": ["SoundObjectLibraryTopComponent"], "active": 0,
    }, "expected only Project SoundObjects in the open right dock")
    right[0]["tree"]["panels"][0] = "LibrariesTopComponent"
    layout.write_text(json.dumps(saved))
    row["stage"] = "migration"
    migration(old, current, project, layout, row)
    row["stage"] = "library"
    with opened(old, env, project, previous=True) as app:
        database_open(app, config)
    db = config / DB
    add_folder(db, "base", 0)
    base = rows(db)
    require(len(base) == 5, "unexpected initial nodes")
    first = Path.cwd() / "initial"
    shutil.copytree(config, first)
    initial = manifest(first)
    with opened(current, env, project) as app:
        database_open(app, config)
        zoom(app, config, 120)
    # Leave a committed transaction in WAL by keeping a read transaction
    # open across the synthetic write and exiting without SQLite shutdown.
    subprocess.run([sys.executable, "-I", "-c", """
import os, pathlib, runpy, sqlite3, sys
path = pathlib.Path(sys.argv[2])
reader = sqlite3.connect(path.as_uri() + '?mode=ro', uri=True)
reader.execute('begin')
reader.execute('select * from library_nodes').fetchall()
runpy.run_path(sys.argv[1])['add_folder'](path, 'new', 1)
os._exit(0)
""", SCRIPT, db], check=True, timeout=10)
    latest = Path.cwd() / "journal"
    shutil.copytree(config, latest)
    changed = manifest(latest)
    row["wal_bytes"] = (latest / (DB + "-wal")).stat().st_size
    require(row["wal_bytes"] > 32 and DB + "-shm" in changed, "missing WAL companions")
    bare = Path.cwd() / "control.sqlite"
    shutil.copyfile(latest / DB, bare)
    require(rows(bare) == base, "main-only control contains the new folder")
    full = Path.cwd() / "control"
    shutil.copytree(latest, full)
    upgraded = rows(full / DB)
    require(len(upgraded) == 6 and all(node in upgraded for node in base)
            and [r[4] for r in upgraded if r[2] == "folder"] == ["base", "new"],
            "missing committed WAL edit")
    for name, backup, expected, level in (("downgrade", latest, upgraded, 120),
                                           ("restore", first, base, 110)):
        env, config = profile(name, backup)
        with opened(old, env, project, previous=True) as app:
            database_open(app, config)
            zoom(app, config, level + 10)
            zoom(app, config, level, "ctrl+minus")
        require(rows(config / DB) == expected, f"{name} library changed")
        for filename in ("zoom-percent", "blue-libraries-state.json"):
            require(digest(config / filename) == digest(backup / filename),
                    f"{name} changed {filename}")
    require(manifest(first) == initial and manifest(latest) == changed
            and digest(project) == WORKLOAD["SINE_SHA256"], "backup or original changed")
    row.update(initial=initial, journal=changed, restored_nodes=len(base), retained_nodes=len(upgraded))


def trial(paths):
    old, current = map(Path, json.loads(paths))
    row = {"status": "failed", "stage": "recovery"}
    try:
        recovery(old, current, row)
        row["stage"] = "library"
        library(old, current, row)
        row.update(status="ok", stage="complete")
    except Exception as error:
        row["error"] = repr(error)
    Path("result.json").write_text(json.dumps(row))


def main():
    if len(sys.argv) != 3 or sys.platform != "linux":
        sys.exit(__doc__)
    paths = [Path(arg).resolve(strict=True) for arg in sys.argv[1:]]
    hashes = [digest(WORKLOAD["executable"](p)) for p in paths]
    require(hashes[0] != hashes[1], "expected distinct binaries")
    fixture = WORKLOAD["FIXTURE"]
    require(digest(fixture) == WORKLOAD["SINE_SHA256"], "unrecognized sine fixture")
    for sig in (signal.SIGTERM, signal.SIGINT):
        signal.signal(sig, WORKLOAD["terminate"])
    row = WORKLOAD["run"](json.dumps(list(map(str, paths))), fixture.read_bytes(), script=SCRIPT)
    WORKLOAD["check_interrupt"]()
    print(json.dumps(dict(previous_sha256=hashes[0], current_sha256=hashes[1], **row)))
    return int(row["status"] != "ok")


if __name__ == "__main__":
    sys.exit(main())
