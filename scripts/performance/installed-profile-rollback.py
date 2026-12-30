"""Opt-in rollback rehearsal for two trusted macOS or Windows package payloads.

Run python3 -I scripts/performance/installed-profile-rollback.py OLD.app NEW.app
or py -3 -I scripts/performance/installed-profile-rollback.py OLD/Blue.exe NEW/Blue.exe
See README-installed-profile-rollback.md for isolation, prerequisites and limits.
"""

from contextlib import closing, contextmanager
import json
import os
from pathlib import Path, PureWindowsPath
import platform
import runpy
import shutil
import signal
import sqlite3
import subprocess
import sys
import tempfile
import wave
import xml.etree.ElementTree as ET

SCRIPT = Path(__file__).resolve()
LINUX = runpy.run_path(str(SCRIPT.with_name("linux-packaged-rollback.py")))
WORKLOAD = LINUX["WORKLOAD"]
DB = LINUX["DB"]
require, digest, manifest = LINUX["require"], LINUX["digest"], LINUX["manifest"]
STAGES = ("previous", "candidate", "downgrade", "restore")


def executable(path, system):
    if system == "darwin":
        require(path.suffix == ".app" and path.is_dir(), "expected a Blue .app")
        path = path / "Contents/MacOS/Blue"
    else:
        require(system == "win32" and path.name.lower() == "blue.exe", "expected Blue.exe")
    require(path.is_file() and not path.is_symlink(), "missing or linked executable")
    return path


def profile(root, system, backup=None):
    root.mkdir(mode=0o700)
    home, temp = root / "home", root / "temp"
    env = {}
    if system == "win32":
        win = PureWindowsPath(os.environ["SystemRoot"])
        require(win.is_absolute(), "missing absolute SystemRoot")
        env.update(SystemRoot=str(win), WINDIR=str(win), PATH=str(win / "System32"),
                   USERPROFILE=str(home), APPDATA=str(home / "AppData/Roaming"),
                   LOCALAPPDATA=str(home / "AppData/Local"))
        Path(env["LOCALAPPDATA"]).mkdir(parents=True)
        config = Path(env["APPDATA"]) / "Blue"
    else:
        require(system == "darwin", "expected macOS or Windows")
        env.update(PATH="/usr/bin:/bin", CFFIXED_USER_HOME=str(home))
        config = home / "Library/Application Support/Blue"
    legacy = root / "legacy"
    legacy.mkdir()
    temp.mkdir()
    config.mkdir(parents=True)
    env.update(HOME=str(home), TMPDIR=str(temp), TMP=str(temp), TEMP=str(temp),
               BLUE_VERIFY_USER_DATA_PATH=str(config), BLUE_LIBRARY_LEGACY=str(legacy),
               CSOUNDRC=str(root / "csoundrc"))
    Path(env["CSOUNDRC"]).touch()
    (legacy / "userInstrumentLibrary.xml").write_text(
        '<instrumentLibrary><instrumentCategory categoryName="Root" isRoot="true">'
        '<instrumentCategory categoryName="Archive" isRoot="false">'
        + LINUX["LEGACY_ITEM"] + '</instrumentCategory></instrumentCategory></instrumentLibrary>',
        encoding="utf-8")
    if backup:
        shutil.copytree(backup, config, dirs_exist_ok=True)
    else:
        old = config.with_name("blue-gpui")
        old.mkdir()
        (old / "zoom-percent").write_bytes(b"110\n")
        regions = []
        for edge, names in (("center", ["Score", "ProjectProperties", "ScoreObjectEditor", "Output"]),
                            ("left", []), ("right", ["Libraries"]), ("bottom", [])):
            tabs = dict(kind="tabs", active=0, panels=[n + "TopComponent" for n in names])
            regions.append(dict(edge=edge, tree=tabs if names else None, open=bool(names),
                                extent=None if edge == "center" else 320, manual=False))
        layout = dict(regions=regions, rails=[], closed=[], windows=[])
        (old / "workbench-project.json").write_text(json.dumps(dict(version=1, layout=layout)))
    return env, config


def projects(folder):
    fixture = WORKLOAD["FIXTURE"]
    study = fixture.with_name("exchange-study.blue")
    require(digest(fixture) == WORKLOAD["SINE_SHA256"] and digest(study) == LINUX["STUDY"],
            "unexpected fixture")
    folder.mkdir()
    with wave.open(str(folder / "source.wav"), "wb") as audio:
        audio.setparams((2, 2, 48000, 0, "NONE", ""))
        audio.writeframes(b"\x01\x00\xff\xff" * 48000)
    doc = ET.parse(fixture)
    doc.find("score").append(ET.parse(study).find("score/trackLayerGroup"))
    for name in STAGES:
        doc.write(folder / (name + ".blue"), encoding="utf-8")
    return manifest(folder)


def recent(data, project, system):
    windows = system == "win32"
    header = b"blue-recent-projects-" + (b"windows" if windows else b"unix") + b"-v1\n"
    require(data.startswith(header), "unexpected Recents header")
    entries = data[len(header):]
    require(len(entries) >= 5 and entries[0] > 0, "missing recent project")
    length = int.from_bytes(entries[1:5], "little")
    require(0 < length <= len(entries) - 5, "invalid recent project length")
    raw = entries[5:5 + length]
    if windows:
        path = raw.decode("utf-16-le").removeprefix("\\\\?\\")
        return PureWindowsPath(path) == PureWindowsPath(project)
    return raw == os.fsencode(project)


@contextmanager
def acquired(path, transaction):
    with closing(sqlite3.connect(path.as_uri() + "?mode=rw", uri=True, timeout=0)) as db:
        try:
            db.execute(transaction)
        except sqlite3.OperationalError as error:
            if error.sqlite_errorcode == sqlite3.SQLITE_BUSY:
                yield False
                return
            raise
        yield True


def busy(path, transaction):
    with acquired(path, transaction) as locked:
        return not locked


def idle(config):
    lease = config / (DB + ".lease.sqlite")
    startup = config / (DB + ".startup.sqlite")
    return ((not lease.exists() or not busy(lease, "BEGIN EXCLUSIVE"))
            and (not startup.exists() or not busy(startup, "BEGIN IMMEDIATE")))


def leased(config):
    lease = config / (DB + ".lease.sqlite")
    startup = config / (DB + ".startup.sqlite")
    if not lease.is_file() or not startup.is_file():
        return False
    # A failed open drops its lease before releasing startup. Observe
    # both locks together so a transient startup lease cannot qualify.
    with acquired(startup, "BEGIN IMMEDIATE") as locked:
        return locked and busy(lease, "BEGIN EXCLUSIVE")


def launch(binary, env, config, project, log, system):
    recents = config / "recent-projects"

    def accepted():
        return recents.is_file() and recent(recents.read_bytes(), project, system)

    require(not accepted() and idle(config), "stale startup evidence")
    # Python readers on Windows can block atomic replacement. Each private
    # profile receives a new path well below the Recents eviction limit.
    previous_size = recents.stat().st_size if recents.is_file() else 0

    def published():
        return recents.is_file() and recents.stat().st_size > previous_size and accepted()

    args = [binary, "--edit-project", "--audio-root", project.parent, project]
    with log.open("xb") as output:
        app = subprocess.Popen(args, env=env, cwd=project.parent, stdin=subprocess.DEVNULL,
                               stdout=output, stderr=subprocess.STDOUT)
        try:
            LINUX["wait"](app, published, "fresh editable project in Recents")
            LINUX["wait"](app, lambda: leased(config), "live lease after startup")
            # Migration state publication ends before the coordinator releases.
            require(LINUX["migration_complete"](config), "legacy import incomplete")
            require(app.poll() is None, "early exit")
            app.terminate()
            status = app.wait(timeout=10)
            # Windows Popen.terminate uses TerminateProcess with exit code 1.
            require(status == (1 if system == "win32" else 0), f"unexpected shutdown {status}")
        finally:
            if app.poll() is None:
                app.kill()
                app.wait(timeout=5)
    require(accepted() and idle(config), "missing Recents or leaked lease")
    return dict(pid=app.pid, exit=status, stop="abrupt" if system == "win32" else "SIGTERM")


def journal(config, backup):
    # An abrupt desktop exit can leave even the schema in WAL. Establish
    # the bare control on the stopped working copy only, never on backups.
    with closing(sqlite3.connect((config / DB).as_uri() + "?mode=rw", uri=True, timeout=0)) as db:
        result = db.execute("pragma wal_checkpoint(truncate)").fetchone()
        require(result == (0, 0, 0), f"candidate checkpoint failed: {result}")
    # Keep a reader alive across commit. Bypass interpreter cleanup in the
    # synthetic writer so the main file alone cannot contain its final edit.
    subprocess.run([sys.executable, "-I", "-c", """
import os, pathlib, runpy, sqlite3, sys
path = pathlib.Path(sys.argv[2])
reader = sqlite3.connect(path.as_uri() + '?mode=ro', uri=True)
reader.execute('begin')
reader.execute('select * from library_nodes').fetchall()
runpy.run_path(sys.argv[1])['add_folder'](path, 'Candidate', 1)
os._exit(0)
""", LINUX["SCRIPT"], config / DB], check=True, timeout=12)
    shutil.copytree(config, backup)
    size = (backup / (DB + "-wal")).stat().st_size
    require(size > 32 and (backup / (DB + "-shm")).is_file(), "missing WAL companions")
    return size


def snapshot(config):
    require(LINUX["migration_complete"](config), "lost migration status")
    path = config / DB
    nodes = LINUX["rows"](path)
    with closing(sqlite3.connect(path.as_uri() + "?mode=ro", uri=True)) as db:
        batches = db.execute("select * from import_batches").fetchall()
        payloads = db.execute("select * from library_item_payloads").fetchall()
    return nodes, batches, payloads, digest(config / "blue-libraries-state.json")


def trial(root, old, current, row, system):
    folder = root / "Media project"
    originals = projects(folder)
    env, config = profile(root / "upgrade", system)
    legacy = manifest(Path(env["BLUE_LIBRARY_LEGACY"]))
    seed = config.with_name("blue-gpui")
    settings = manifest(seed)
    initial, latest = root / "initial", root / "journal"
    row.update(projects=originals, legacy=legacy, launches=[])
    for stage in STAGES:
        row["stage"] = stage
        if stage == "candidate":
            (config / "zoom-percent").write_bytes(b"120\n")
        if stage in ("downgrade", "restore"):
            env, config = profile(root / stage, system, latest if stage == "downgrade" else initial)
        project = folder / (stage + ".blue")
        result = launch(current if stage == "candidate" else old, env, config, project,
                        root / (stage + ".log"), system)
        level = 120 if stage in ("candidate", "downgrade") else 110
        require((config / "zoom-percent").read_bytes() == f"{level}\n".encode(), "zoom changed")
        require(manifest(folder) == originals and manifest(Path(env["BLUE_LIBRARY_LEGACY"])) == legacy,
                "project, WAV or legacy input changed")
        require(digest(config / "workbench-project.json") == settings["workbench-project.json"],
                "changed migrated layout")
        actual = snapshot(config)
        if stage == "previous":
            LINUX["migrated_snapshot"](config)
            base = actual
            shutil.copytree(config, initial)
            row["initial"] = manifest(initial)
        elif stage == "candidate":
            require(actual == base, "upgrade changed migration")
            row["wal_bytes"] = journal(config, latest)
            row["journal"] = manifest(latest)
            bare = root / "bare.sqlite"
            shutil.copyfile(latest / DB, bare)
            require(LINUX["rows"](bare) == base[0], "main file includes journal edit")
            upgraded = snapshot(config)
            extra = [node for node in upgraded[0] if node not in base[0]]
            require(len(extra) == 1 and extra[0][1:3] == ("instrument", "folder")
                    and extra[0][4] == "Candidate" and all(n in upgraded[0] for n in base[0])
                    and upgraded[1:] == base[1:], "unexpected journal contents")
        else:
            require(actual == (upgraded if stage == "downgrade" else base), "rollback changed data")
        row["launches"].append(dict(stage=stage, zoom_file=level, nodes=len(actual[0]), **result))
    require(manifest(initial) == row["initial"] and manifest(latest) == row["journal"],
            "changed preserved backup")
    require(manifest(seed) == settings, "changed legacy settings")


def interrupted(signum, frame):
    raise KeyboardInterrupt(f"signal {signum}")


def main():
    if len(sys.argv) != 3 or sys.platform not in ("darwin", "win32"):
        sys.exit(__doc__)
    paths = [executable(Path(arg).resolve(strict=True), sys.platform) for arg in sys.argv[1:]]
    hashes = list(map(digest, paths))
    require(hashes[0] != hashes[1], "expected two distinct executables")
    signal.signal(signal.SIGTERM, interrupted)
    root = Path(tempfile.mkdtemp(prefix="blue-rollback-")).resolve()
    row = dict(system=sys.platform, machine=platform.machine(), previous_sha256=hashes[0],
               candidate_sha256=hashes[1], status="failed", stage="setup")
    try:
        trial(root, *paths, row, sys.platform)
        require(list(map(digest, paths)) == hashes, "executable changed")
        shutil.rmtree(root)
        row.update(status="ok", stage="complete")
    except (Exception, KeyboardInterrupt) as error:
        row.update(error=repr(error), retained=str(root))
    print(json.dumps(row))
    return int(row["status"] != "ok")


if __name__ == "__main__":
    sys.exit(main())
