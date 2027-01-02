"""Opt-in Linux package diagnostic. Run on a disposable test host.

python3 scripts/performance/linux-packaged-workload.py /path/to/AppDir/AppRun [--count 1]
python3 scripts/performance/linux-packaged-workload.py /opt/blue-test/Blue --paired-mesa --after-marker save
One JSON line per fresh profile. Paired mode runs two launches per count.
Only Mesa's private shader cache survives between the launches in a pair.
The framebuffer and process counters are sampled only in paired mode.
X11 titles are observations, not presented frames.
RSS sums include shared pages once per process and can miss short-lived children.
"""

import argparse
import binascii
from contextlib import suppress
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import signal
import struct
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
    if args[0] == "getwindowname":
        return result.stdout.removesuffix("\n")
    return result.stdout.strip()


def project_title(filename, *, modified=False):
    return f"Blue - {filename}" + (" - [modified]" if modified else "")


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


def verify_phrase_timing(project):
    phrase = project.find("score/soundObject/soundLayer/soundObject")
    if (float(phrase.findtext("startTime[@type='BEATS']/csoundBeats", "nan")) != 0
            or float(phrase.findtext("subjectiveDuration[@type='BEATS']/csoundBeats", "nan")) != 2):
        raise ValueError("original Sine Phrase timing changed on first Save")


def executable(launcher):
    packages = ("blue-test", "blue-beta")
    if launcher.name == "AppRun":
        payloads = [launcher.parent / name for name in packages]
        present = [path for path in payloads if path.exists() or path.is_symlink()]
        if len(present) != 1 or present[0].is_symlink():
            raise ValueError("expected exactly one packaged AppRun payload")
        binary = present[0] / "Blue"
        if binary.is_symlink() or not binary.is_file() or not os.access(binary, os.X_OK):
            raise ValueError("expected a regular executable Blue in the AppRun payload")
        return binary
    if launcher.is_absolute() and launcher.parts[-3:] in [
        ("opt", name, "Blue") for name in packages
    ]:
        return launcher
    raise ValueError("expected extracted AppRun or absolute .../opt/{blue-test,blue-beta}/Blue")


def framebuffer(data):
    # Xvfb -fbdir writes an XWD header, name, color map and pixel buffer.
    # The diagnostic targets a 24-bit visual on little-endian Linux.
    header = struct.unpack_from(">25I", data)
    if (header[0] < 100 or header[1:6] != (7, 2, 24, 1200, 900)
            or header[6:13] != (0, 0, 32, 0, 32, 32, 4800)
            or header[13:17] != (4, 0xff0000, 0xff00, 0xff)):
        raise ValueError("unexpected Xvfb framebuffer format")
    start = header[0] + 12 * header[19]
    end = start + 4800 * 900
    if len(data) < end:
        raise ValueError("incomplete Xvfb framebuffer")
    # The Score marker flag is #ffd68a. Count only pixel-aligned BGR hits.
    # A window may be in the middle of a repaint when sampled.
    flags = 0
    offset = start
    while (offset := data.find(b"\x8a\xd6\xff", offset, end)) != -1:
        if (offset - start) % 4 == 0:
            flags += 1
        offset += 3
    return binascii.crc32(memoryview(data)[start:end]), flags


def cpu_ticks(stat):
    # A Linux task name can contain spaces and parentheses.
    fields = stat.rsplit(")", 1)[1].split()
    return int(fields[11]) + int(fields[12])


def observe(pid, elapsed):
    start = elapsed()
    proc = Path("/proc") / str(pid)
    main = cpu_ticks((proc / "task" / str(pid) / "stat").read_text())
    total = cpu_ticks((proc / "stat").read_text())
    crc, flags = framebuffer(Path("Xvfb_screen0").read_bytes())
    return [start, elapsed(), main, total, crc, flags]


def measure(app, origin, row, binary, after_marker="undo", probe=False, *,
            edit_sequence=None, frame_checks=None, expected_sha256=None):
    samples = row["rss"] = []
    events = row["events_us"] = {}

    if probe:
        row["ticks_per_second"] = os.sysconf("SC_CLK_TCK")
        row["observation_fields"] = ["start_us", "end_us", "main_ticks", "process_ticks",
                                     "screen_crc32", "marker_color_pixels"]
        row["observations"] = []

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
        # Keep the first title time even if the corresponding pixels arrive later.
        stage = row["stage"]
        check = (frame_checks or {}).get(stage)
        previous = None
        deadline = time.monotonic() + 20
        while True:
            if app.poll() is not None:
                raise RuntimeError(f"Blue exited early with {app.returncode}")
            sample()
            stable = False
            if probe and row["stage"] != "retained":
                reading = observe(app.pid, elapsed)
                row["observations"].append(reading)
                if check and check(*reading[4:]):
                    if previous and previous[5] == reading[5]:
                        stable = True
                        events.setdefault(stage + "_first", previous[1])
                        events.setdefault(stage + "_confirmed", reading[1])
                    previous = reading
                else:
                    previous = None
            ids = windows()
            try:
                titles = [(wid, xdotool("getwindowname", wid)) for wid in ids]
            except RuntimeError:
                # Close Project may replace the mapped window between queries.
                if windows() == ids:
                    raise
                titles = []
            if len(titles) == 1 and titles[0][1] == expected:
                if not check:
                    return titles[0][0]
                events.setdefault(stage, elapsed())
                if stable:
                    events[stage + "_ready"] = elapsed()
                    return titles[0][0]
            if time.monotonic() >= deadline:
                if check and not stable:
                    raise TimeoutError(f"missing stable {stage} framebuffer, saw titles {titles!r}")
                raise TimeoutError(f"expected {expected!r}, saw {titles!r}")
            time.sleep(0.01)

    def step(name, key, expected):
        row["stage"] = name
        events[name + "_key"] = elapsed()
        xdotool("key", key)
        window = wait_title(expected)
        events.setdefault(name, elapsed())
        sample(name)
        return window

    clean = project_title(FIXTURE.name)
    dirty = project_title(FIXTURE.name, modified=True)
    row["stage"] = "open"
    window = wait_title(clean)
    events["open"] = elapsed()
    if not Path(f"/proc/{app.pid}/exe").samefile(binary):
        raise RuntimeError("AppRun did not exec the expected Blue binary")
    sample("open")
    xdotool("windowfocus", "--sync", window)
    if frame_checks and "settled" in frame_checks:
        row["stage"] = "settled"
        wait_title(clean)
    if edit_sequence is not None:
        edit_sequence(step, clean, dirty)
    else:
        step("marker", "ctrl+m", dirty)
        if after_marker == "undo":
            step("undo", "ctrl+z", clean)
            step("redo", "ctrl+shift+z", dirty)
        step("save", "ctrl+s", clean)
        project = ET.parse("sine.blue").getroot()
        verify_save(project)
        if frame_checks:
            verify_phrase_timing(project)
    if expected_sha256 is not None:
        row["stage"] = "identity"
        with Path(f"/proc/{app.pid}/exe").open("rb") as stream:
            row["running_sha256"] = hashlib.file_digest(stream, "sha256").hexdigest()
        if row["running_sha256"] != expected_sha256:
            raise ValueError("running image differs from the original candidate")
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


def trial(launcher, after_marker="undo", *, edit_sequence=None, frame_checks=None,
          expected_sha256=None):
    row = {"stage": "launch", "status": "failed"}
    try:
        origin = time.monotonic_ns()
        app = subprocess.Popen([launcher, "--edit-project", str(Path.cwd() / "sine.blue")],
                               stdout=sys.stderr, stdin=subprocess.DEVNULL)
        try:
            measure(app, origin, row, executable(Path(launcher)), after_marker,
                    probe="MESA_SHADER_CACHE_DIR" in os.environ, edit_sequence=edit_sequence,
                    frame_checks=frame_checks, expected_sha256=expected_sha256)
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


def live_group_members(group):
    members = []
    for entry in Path("/proc").iterdir():
        if not entry.name.isdecimal():
            continue
        pid = int(entry.name)
        try:
            if os.getpgid(pid) != group:
                continue
            # Recheck the group after opening stat in case a helper exited
            # and another process acquired its PID. Zombies cannot use files.
            fields = (entry / "stat").read_bytes().rsplit(b")", 1)[1].split()
            if int(fields[2]) == group and fields[0] not in (b"Z", b"X"):
                members.append(pid)
        except (FileNotFoundError, ProcessLookupError):
            continue
    return members


def wait_for_group(group):
    deadline = time.monotonic() + 3
    while (members := live_group_members(group)) and time.monotonic() < deadline:
        time.sleep(0.05)
    return members


def run(launcher, fixture, *, script=Path(__file__).resolve(), cache=None, after_marker="undo",
        preserve_cache=None):
    root = Path(tempfile.mkdtemp(prefix="blue-workload-")).resolve()
    row = None
    safe_to_remove = True
    try:
        (root / "sine.blue").write_bytes(fixture)
        # No CLI switch bypasses the private X server or D-Bus session.
        env = environment(root)
        options = "-screen 0 1200x900x24 -nolisten tcp"
        if cache is not None:
            env["MESA_SHADER_CACHE_DIR"] = str(cache)
            options += " -fbdir ."
        command = ["xvfb-run", "-a", "-s", options,
                   "dbus-run-session", "--", sys.executable, "-I", "-c",
                   'import runpy,sys; runpy.run_path(sys.argv[1])["trial"](*sys.argv[2:])',
                   str(script), str(launcher)]
        if after_marker != "undo":
            command.append(after_marker)
        session = subprocess.Popen(command, cwd=root, env=env,
                                   start_new_session=True, stdout=sys.stderr)
        safe_to_remove = False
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
            if row["status"] == "ok":
                members = wait_for_group(session.pid)
                if members:
                    row.update(status="failed", stage="cleanup",
                               error=f"live private group members after grace: {members}")
                else:
                    safe_to_remove = True
            return row
        finally:
            try:
                if not safe_to_remove:
                    # Keep the group ID reserved while helpers retire. Let
                    # Xvfb release its lock before escalating to SIGKILL.
                    for sig in (signal.SIGTERM, signal.SIGKILL):
                        with suppress(ProcessLookupError):
                            os.killpg(session.pid, sig)
                        if not wait_for_group(session.pid):
                            safe_to_remove = True
                            break
            finally:
                session.wait(timeout=5)
    finally:
        try:
            if not safe_to_remove:
                if preserve_cache is not None:
                    preserve_cache()
                raise RuntimeError("private process group retirement was not confirmed")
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


def cache_counts(cache):
    # Count Mesa's multi-file cache entries separately from its preallocated
    # index. Other storage layouts cannot prove priming.
    sizes = {p.relative_to(cache).as_posix(): p.stat().st_size
             for p in cache.rglob("*") if p.is_file() and not p.is_symlink()}
    entries = [size for name, size in sizes.items() if size and
               re.fullmatch(r"mesa_shader_cache/[0-9a-f]{2}/[0-9a-f]{38}", name)]
    return dict(cache_files=len(sizes), cache_bytes=sum(sizes.values()),
                shader_files=len(entries), shader_bytes=sum(entries))


def trials(launcher, fixture, after_marker, paired):
    def attempt(cache=None):
        check_interrupt()
        try:
            return run(launcher, fixture, cache=cache, after_marker=after_marker)
        except Exception as error:
            return {"status": "failed", "stage": "session", "error": str(error)}

    if not paired:
        yield attempt()
        return
    with tempfile.TemporaryDirectory(prefix="blue-mesa-") as directory:
        cache = Path(directory).resolve()
        for condition in ("empty", "reused"):
            row = attempt(cache)
            counts = cache_counts(cache)
            row.update(mesa_cache=condition, **{k + "_after": v for k, v in counts.items()})
            if row["status"] == "ok" and not counts["shader_files"]:
                row.update(status="failed", stage="cache", error="no recognized Mesa shader payloads")
            yield row
            if row["status"] != "ok":
                break


def main():
    signal.signal(signal.SIGTERM, terminate)
    signal.signal(signal.SIGINT, terminate)
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("launcher", type=Path)
    parser.add_argument("--count", type=int, default=5)
    parser.add_argument("--after-marker", choices=("undo", "save"), default="undo")
    parser.add_argument("--paired-mesa", action="store_true")
    args = parser.parse_args()
    if args.launcher.name != "AppRun" and not args.launcher.is_absolute():
        parser.error("installed Blue requires an absolute path")
    launcher = args.launcher.resolve(strict=True)
    if sys.platform != "linux" or args.count < 1:
        parser.error("requires Linux and a positive count")
    try:
        binary = executable(launcher)
    except ValueError as error:
        parser.error(str(error))
    fixture = FIXTURE.read_bytes()
    if hashlib.sha256(fixture).hexdigest() != SINE_SHA256:
        parser.error("unrecognized sine.blue")
    with binary.open("rb") as stream:
        digest = hashlib.file_digest(stream, "sha256").hexdigest()
    failed = False
    for index in range(1, args.count + 1):
        for row in trials(launcher, fixture, args.after_marker, args.paired_mesa):
            print(json.dumps(dict(trial=index, binary_sha256=digest, fixture_sha256=SINE_SHA256,
                                  after_marker=args.after_marker, **row)), flush=True)
            failed |= row["status"] != "ok"
    check_interrupt()
    return int(failed)


if __name__ == "__main__":
    sys.exit(main())
