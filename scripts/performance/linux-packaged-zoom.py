"""Opt-in installed Linux zoom restart diagnostic on a disposable test host.

python3 -I scripts/performance/linux-packaged-zoom.py /opt/blue-test/Blue --count 100 > zoom.jsonl
Requires Python 3.11+, xvfb-run with Xvfb and xauth, dbus-run-session and xdotool.
Set VK_DRIVER_FILES explicitly to the Mesa software Vulkan ICD JSON file.
One row per private session. Each has a seed launch plus up to 20 restarts.
Times include xdotool and Xvfb sampling. They cannot establish first paint,
physical display latency or the multi-window desktop acceptance threshold.
"""

import argparse
import hashlib
import json
import os
from pathlib import Path
import runpy
import signal
import sys
import tempfile
import time
import xml.etree.ElementTree as ET

SCRIPT = Path(__file__).resolve()
ROLLBACK = runpy.run_path(str(SCRIPT.with_name("linux-packaged-rollback.py")))
WORKLOAD = ROLLBACK["WORKLOAD"]
X = WORKLOAD["xdotool"]
BATCH = 20  # Stay within the shared per-session watchdog.
LEVELS = (110, 120, 130, 100)


def flag_pixels():
    return WORKLOAD["framebuffer"](Path("Xvfb_screen0").read_bytes())[1]


def matches(pixels, percent):
    # marker_flag() paints one right triangle of side 10 design units.
    # Count opaque gold interiors only, excluding the antialiased diagonal.
    side = percent // 10
    return abs(pixels - side * (side - 1) // 2) <= 4


def observe(app, event, percent, start, reference=None):
    """Require two consecutive matching samples, including the pre-quit reference."""
    samples = event["samples_us_pixels"] = []
    previous = None

    def visible():
        nonlocal previous
        pixels = flag_pixels()
        samples.append([(time.monotonic_ns() - start) // 1000, pixels])
        valid = matches(pixels, percent) and (reference is None or pixels == reference)
        stable = valid and previous == pixels
        previous = pixels
        return stable

    ROLLBACK["wait"](app, visible, f"expected a stable {percent}% marker, reference {reference}")
    event["first_of_pair_us"] = samples[-2][0]
    return previous


def running_digest(pid):
    return ROLLBACK["digest"](Path(f"/proc/{pid}/exe"))


def sequence(launcher, count, digest, row):
    project = Path.cwd() / "sine.blue"
    env = os.environ.copy()
    preference = Path(env["XDG_CONFIG_HOME"]) / "Blue/zoom-percent"
    reference = None
    saved = None
    for index in range(count + 1):
        before = LEVELS[(index - 1) % len(LEVELS)] if index else 100
        launch = {"restart": index, "expected_percent": before}
        row["launches"].append(launch)
        row["stage"] = "between launches"
        if flag_pixels() != 0:
            raise ValueError("stale marker pixels before launch")
        if index and preference.read_text().strip() != str(before):
            raise ValueError("wrong preference before restart")
        row["stage"] = "open"
        start = time.monotonic_ns()
        with ROLLBACK["opened"](launcher, env, project) as app:
            launch["pid"] = app.pid
            if not index:
                row["stage"] = "seed marker"
                X("key", "ctrl+m")
                ROLLBACK["focus"](app, WORKLOAD["project_title"](project.name, modified=True))
                X("key", "ctrl+s")
                ROLLBACK["focus"](app, WORKLOAD["project_title"](project.name))
                WORKLOAD["verify_save"](ET.parse(project).getroot())
                saved = project.read_bytes()
            row["stage"] = "restore"
            launch["initial"] = {}
            observe(app, launch["initial"], before, start, reference)
            if index < count:
                after = LEVELS[index % len(LEVELS)]
                key = "ctrl+0" if after == 100 else "ctrl+shift+equal"
                change = launch["activation"] = {"key": key, "target_percent": after}
                row["stage"] = "activate"
                start = time.monotonic_ns()
                X("key", key)
                reference = observe(app, change, after, start)
                row["stage"] = "persist"
                ROLLBACK["wait"](app, lambda: preference.is_file()
                                 and preference.read_text().strip() == str(after),
                                 f"persist {after}%")
            # Hash the running image after sampling. The installed pathname
            # can point at a different candidate between any two launches.
            row["stage"] = "identity"
            launch["binary_sha256"] = running_digest(app.pid)
            if launch["binary_sha256"] != digest:
                raise ValueError("running image differs from the original candidate")
            row["stage"] = "quit"
        launch["saved_percent"] = preference.read_text().strip()
        if launch["saved_percent"] != str(after if index < count else before):
            raise ValueError("wrong preference after Quit")
        if project.read_bytes() != saved:
            raise ValueError("zoom changed the saved project")
        row["restarts"] = index


def trial(launcher, request):
    row = {"status": "failed", "stage": "launch", "launches": [], "restarts": 0}
    try:
        count, digest = json.loads(request)
        sequence(Path(launcher), count, digest, row)
        row.update(status="ok", stage="complete")
    except Exception as error:
        row["error"] = str(error)
    Path("result.json").write_text(json.dumps(row))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("launcher", type=Path)
    parser.add_argument("--count", type=int, default=100)
    args = parser.parse_args()
    if sys.platform != "linux" or not args.launcher.is_absolute() or args.count < 1:
        parser.error("requires Linux, an absolute installed path and a positive restart count")
    launcher = args.launcher.resolve(strict=True)
    if launcher.name != "Blue":
        parser.error("expected an installed .../opt/blue-test/Blue")
    binary = WORKLOAD["executable"](launcher)
    digest = ROLLBACK["digest"](binary)
    fixture = WORKLOAD["FIXTURE"].read_bytes()
    if hashlib.sha256(fixture).hexdigest() != WORKLOAD["SINE_SHA256"]:
        parser.error("unrecognized sine.blue")
    for sig in (signal.SIGTERM, signal.SIGINT):
        signal.signal(sig, WORKLOAD["terminate"])
    for offset in range(0, args.count, BATCH):
        WORKLOAD["check_interrupt"]()
        count = min(args.count - offset, BATCH)
        try:
            with tempfile.TemporaryDirectory(prefix="blue-zoom-mesa-") as cache:
                # The workload's optional worker argument carries the same candidate across batches.
                row = WORKLOAD["run"](launcher, fixture, script=SCRIPT,
                                      cache=Path(cache).resolve(),
                                      after_marker=json.dumps([count, digest]))
            if row["status"] == "ok" and row["restarts"] != count:
                raise ValueError("incomplete restart batch")
        except Exception as error:
            row = {"status": "failed", "stage": "session", "error": str(error)}
        print(json.dumps(dict(offset=offset, requested=count, binary_sha256=digest,
                              fixture_sha256=WORKLOAD["SINE_SHA256"], **row)), flush=True)
        if row["status"] != "ok":
            return 1
    WORKLOAD["check_interrupt"]()
    return 0


if __name__ == "__main__":
    sys.exit(main())
