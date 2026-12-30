"""Opt-in Linux AppDir diagnostic. Run on a disposable test host.

python3 scripts/performance/linux-packaged-workload.py /path/to/AppDir/AppRun [--count 1]
One JSON line per fresh profile. X11 titles are observations, not presented frames.
RSS sums include shared pages once per process and can miss short-lived children.
"""

import argparse
from contextlib import suppress
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import xml.etree.ElementTree as ET

FIXTURE = Path(__file__).resolve().parents[2] / "rust/fixtures/sine.blue"
SINE_SHA256 = "5aa4cb1bda9456faf10ad2fed085ed245d028b15e424cad378dad98fafe32f3f"


def environment(root):
    # Allowlist only the host tools and software Vulkan driver. In particular
    # never forward display, session bus, Blue, library or script settings.
    env = {"PATH": os.environ["PATH"], "LANG": "C.UTF-8",
           "VK_DRIVER_FILES": os.environ["VK_DRIVER_FILES"]}
    for name in ("HOME", "TMPDIR", "XDG_CONFIG_HOME", "XDG_CACHE_HOME",
                 "XDG_DATA_HOME", "XDG_STATE_HOME", "XDG_RUNTIME_DIR", "BLUE_LIBRARY_LEGACY"):
        folder = root / name
        folder.mkdir(mode=0o700)
        env[name] = str(folder)
    profile = root / "XDG_CONFIG_HOME/Blue"
    profile.mkdir(mode=0o700)
    env["BLUE_VERIFY_USER_DATA_PATH"] = str(profile)
    (root / "csoundrc").touch()
    env["CSOUNDRC"] = str(root / "csoundrc")
    return env


def tree_rss(pid):
    """Read all threads' children, including helpers spawned by worker threads."""
    pending = {pid}
    seen = set()
    total = 0
    while pending:
        current = pending.pop()
        if current in seen:
            continue
        proc = Path("/proc") / str(current)
        try:
            resident = int((proc / "statm").read_text().split()[1])
            seen.add(current)
            total += resident
            for task in (proc / "task").iterdir():
                try:
                    pending.update(map(int, (task / "children").read_text().split()))
                except ProcessLookupError:
                    continue
                except FileNotFoundError:
                    if task.exists():
                        raise
        except (FileNotFoundError, ProcessLookupError):
            if current == pid or proc.exists():
                raise
    return total * os.sysconf("SC_PAGE_SIZE") // 1024, len(seen)


def xdotool(*args, search=False):
    result = subprocess.run(["xdotool", *args], capture_output=True, text=True, timeout=3)
    if search and result.returncode == 1 and not result.stderr:
        return ""
    if result.returncode:
        raise RuntimeError(f"xdotool {args[0]} failed: {result.stderr.strip()}")
    return result.stdout.strip()


def verify_save(project):
    markers = project.findall("markersList/marker")
    if (project.tag != "blueData" or len(markers) != 1
            or markers[0].get("name") != "Marker 1"
            or float(markers[0].findtext("time[@type='BEATS']/csoundBeats", "nan")) != 0):
        raise ValueError("expected Marker 1 at beat zero")
    phrases = project.findall("score/soundObject/soundLayer/soundObject")
    if (len(phrases) != 1 or phrases[0].get("type") != "blue.soundObject.GenericScore"
            or phrases[0].findtext("name") != "Sine Phrase"
            or phrases[0].findtext("score") != "i1 0 2 440 0.2"):
        raise ValueError("original Sine Phrase did not survive Save")


def measure(app, origin, row, binary):
    samples = row["rss"] = []
    events = row["events_us"] = {}

    def elapsed():
        return (time.monotonic_ns() - origin) // 1000

    def sample(label=None):
        now = elapsed()
        if label or not samples or now - samples[-1][0] >= 100_000:
            kib, count = tree_rss(app.pid)
            samples.append([now, kib, count, label])

    def windows():
        return xdotool("search", "--onlyvisible", "--pid", str(app.pid), search=True).split()

    def wait_title(expected):
        deadline = time.monotonic() + 20
        while True:
            if app.poll() is not None:
                raise RuntimeError(f"Blue exited early with {app.returncode}")
            sample()
            ids = windows()
            try:
                titles = [(wid, xdotool("getwindowname", wid)) for wid in ids]
            except RuntimeError:
                # Close Project may replace the mapped window between queries.
                if windows() == ids:
                    raise
                titles = []
            if len(titles) == 1 and titles[0][1] == expected:
                return titles[0][0]
            if time.monotonic() >= deadline:
                raise TimeoutError(f"expected {expected!r}, saw {titles!r}")
            time.sleep(0.01)

    def step(name, key, expected):
        row["stage"] = name
        events[name + "_key"] = elapsed()
        xdotool("key", key)
        window = wait_title(expected)
        events[name] = elapsed()
        sample(name)
        return window

    clean = "sine.blue  —  Blue"
    dirty = "sine.blue *  —  Blue"
    row["stage"] = "open"
    window = wait_title(clean)
    events["open"] = elapsed()
    if not Path(f"/proc/{app.pid}/exe").samefile(binary):
        raise RuntimeError("AppRun did not exec the expected Blue binary")
    sample("open")
    xdotool("windowfocus", "--sync", window)
    step("marker", "ctrl+m", dirty)
    step("undo", "ctrl+z", clean)
    step("redo", "ctrl+shift+z", dirty)
    step("save", "ctrl+s", clean)
    verify_save(ET.parse("sine.blue").getroot())
    window = step("close", "ctrl+shift+w", "Blue")
    row["stage"] = "retained"
    while elapsed() - events["close"] < 5_000_000:
        sample()
        time.sleep(0.01)
    sample("retained")
    if wait_title("Blue") != window:
        raise RuntimeError("Welcome window changed")
    row["stage"] = "quit"
    xdotool("windowfocus", "--sync", window)
    events["quit_key"] = elapsed()
    xdotool("key", "ctrl+q")
    if app.wait(timeout=15):
        raise RuntimeError(f"Blue exited with {app.returncode}")
    events["exit"] = elapsed()
    row["peak_sampled_kib"] = max(point[1] for point in samples)
    row["stage"] = "complete"


def trial(launcher):
    row = {"stage": "launch", "status": "failed"}
    try:
        origin = time.monotonic_ns()
        app = subprocess.Popen([launcher, "--edit-project", str(Path.cwd() / "sine.blue")],
                               stdout=sys.stderr, stdin=subprocess.DEVNULL)
        try:
            measure(app, origin, row, Path(launcher).parent / "blue-test/Blue")
            row["status"] = "ok"
        finally:
            if app.poll() is None:
                app.terminate()
                try:
                    app.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    app.kill()
                    app.wait(timeout=3)
    except Exception as error:
        row["error"] = str(error)
    Path("result.json").write_text(json.dumps(row))


def mounted(root):
    # Mountinfo escapes whitespace and backslashes with three octal digits.
    prefix = os.fsencode(root)
    for line in Path("/proc/self/mountinfo").read_bytes().splitlines():
        point = re.sub(rb"\\([0-7]{3})", lambda m: bytes([int(m[1], 8)]), line.split()[4])
        if point == prefix or point.startswith(prefix + b"/"):
            return True
    return False


def remove_profile(root):
    # Session services can outlive dbus-run-session. Never descend through
    # their live mounts, even if the mount is unresponsive.
    deadline = time.monotonic() + 10
    while mounted(root):
        if time.monotonic() >= deadline:
            raise TimeoutError(f"private mount still active under {root}")
        time.sleep(0.1)
    shutil.rmtree(root)


def run(launcher, fixture, *, script=Path(__file__).resolve()):
    root = Path(tempfile.mkdtemp(prefix="blue-workload-")).resolve()
    row = None
    try:
        (root / "sine.blue").write_bytes(fixture)
        # No CLI switch bypasses the private X server or D-Bus session.
        command = ["xvfb-run", "-a", "-s", "-screen 0 1200x900x24 -nolisten tcp",
                   "dbus-run-session", "--", sys.executable, "-I", "-c",
                   'import runpy,sys; runpy.run_path(sys.argv[1])["trial"](sys.argv[2])',
                   str(script), str(launcher)]
        session = subprocess.Popen(command, cwd=root, env=environment(root),
                                   start_new_session=True, stdout=sys.stderr)
        success = False
        try:
            # Keep the leader unreaped until the last possible group signal.
            # Even if xvfb-run exits early, Linux cannot reuse this group ID.
            deadline = time.monotonic() + 180
            while True:
                check_interrupt()
                exit_info = os.waitid(os.P_PID, session.pid, os.WEXITED | os.WNOHANG | os.WNOWAIT)
                if exit_info:
                    break
                if time.monotonic() >= deadline:
                    raise TimeoutError("private X session timed out")
                time.sleep(0.05)
            if exit_info.si_code != os.CLD_EXITED or exit_info.si_status:
                raise RuntimeError(f"private session exited abnormally: {exit_info}")
            row = json.loads((root / "result.json").read_text())
            success = row["status"] == "ok"
            return row
        finally:
            if not success:
                # Let Xvfb release its socket and lock before forcing any
                # remaining helpers out of our private process group.
                with suppress(ProcessLookupError):
                    os.killpg(session.pid, signal.SIGTERM)
                    time.sleep(3)
                    os.killpg(session.pid, signal.SIGKILL)
            session.wait(timeout=5)
    finally:
        try:
            remove_profile(root)
        except Exception as error:
            detail = f"Could not remove {root}: {error}"
            print(detail, file=sys.stderr)
            if row is not None:
                row["cleanup_error"] = detail
                if row["status"] == "ok":
                    row.update(status="failed", stage="cleanup")


interrupted = None


def terminate(signum, _frame):
    # Defer interruption through Popen and cleanup so neither can be split.
    global interrupted
    interrupted = signum


def check_interrupt():
    if interrupted is not None:
        raise SystemExit(128 + interrupted)


def main():
    signal.signal(signal.SIGTERM, terminate)
    signal.signal(signal.SIGINT, terminate)
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("launcher", type=Path)
    parser.add_argument("--count", type=int, default=5)
    args = parser.parse_args()
    launcher = args.launcher.resolve(strict=True)
    if sys.platform != "linux" or launcher.name != "AppRun" or args.count < 1:
        parser.error("requires Linux, extracted AppRun and a positive count")
    fixture = FIXTURE.read_bytes()
    if hashlib.sha256(fixture).hexdigest() != SINE_SHA256:
        parser.error("unrecognized sine.blue")
    binary = launcher.parent / "blue-test/Blue"
    with binary.open("rb") as stream:
        digest = hashlib.file_digest(stream, "sha256").hexdigest()
    failed = False
    for index in range(1, args.count + 1):
        check_interrupt()
        try:
            row = run(launcher, fixture)
        except Exception as error:
            row = {"status": "failed", "stage": "session", "error": str(error)}
        print(json.dumps(dict(trial=index, binary_sha256=digest, fixture_sha256=SINE_SHA256,
                              **row)), flush=True)
        failed |= row["status"] != "ok"
    check_interrupt()
    return int(failed)


if __name__ == "__main__":
    sys.exit(main())
