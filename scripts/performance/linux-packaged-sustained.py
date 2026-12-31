"""Opt-in repeated Linux package edits on a disposable host.

python3 scripts/performance/linux-packaged-sustained.py /opt/blue-test/Blue [--count 3]
Use the same Xvfb and software Vulkan setup as linux-packaged-workload.py.
Print one JSON row per fresh launch. Sampled RSS alone cannot establish a leak.
"""

import argparse
import hashlib
import json
from pathlib import Path
import runpy
import signal
import sys
import xml.etree.ElementTree as ET


SCRIPT = Path(__file__).resolve()
WORKLOAD = runpy.run_path(str(SCRIPT.with_name("linux-packaged-workload.py")))
CYCLES = 20


def score_snapshot(project):
    scores = project.findall("score")
    if len(scores) != 1:
        raise ValueError("expected exactly one Score")
    return ET.tostring(scores[0])


def edit_cycles(step, clean, dirty):
    baseline = None
    for index in range(1, CYCLES + 1):
        prefix = f"cycle_{index:02d}_"
        step(prefix + "marker", "ctrl+m", dirty)
        step(prefix + "undo", "ctrl+z", clean)
        step(prefix + "redo", "ctrl+shift+z", dirty)
        step(prefix + "save", "ctrl+s", clean)
        marked = ET.parse("sine.blue").getroot()
        WORKLOAD["verify_save"](marked)
        if baseline is None:
            phrase = marked.find("score/soundObject/soundLayer/soundObject")
            if (float(phrase.findtext("startTime[@type='BEATS']/csoundBeats", "nan")) != 0
                    or float(phrase.findtext("subjectiveDuration[@type='BEATS']/csoundBeats", "nan")) != 2):
                raise ValueError("original Sine Phrase timing changed on first Save")
            baseline = score_snapshot(marked)
        elif score_snapshot(marked) != baseline:
            raise ValueError("Score changed after a marked Save")
        if index == CYCLES:
            break

        # Undo across the savepoint and persist the empty marker list.
        # The next Add branches from that clean project, never stacking flags.
        step(prefix + "remove", "ctrl+z", dirty)
        step(prefix + "save_empty", "ctrl+s", clean)
        empty = ET.parse("sine.blue").getroot()
        if empty.tag != "blueData" or empty.findall("markersList/marker"):
            raise ValueError("expected no markers after Undo and Save")
        if score_snapshot(empty) != baseline:
            raise ValueError("Score changed after Undo and Save")

    final = ET.parse("sine.blue").getroot()
    WORKLOAD["verify_save"](final)
    if score_snapshot(final) != baseline:
        raise ValueError("Score changed before Close")


def trial(launcher):
    WORKLOAD["trial"](launcher, edit_sequence=edit_cycles)


def run(launcher, fixture):
    row = WORKLOAD["run"](launcher, fixture, script=SCRIPT)
    if row["status"] == "ok":
        readings = {label: kib for _, kib, _, label in row["rss"] if label}
        row["baseline_kib"] = readings["open"]
        row["retained_kib"] = readings["retained"]
    return row


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("launcher", type=Path)
    parser.add_argument("--count", type=int, default=3)
    args = parser.parse_args()
    if sys.platform != "linux" or not args.launcher.is_absolute() or args.count < 1:
        parser.error("requires Linux, an absolute package path and a positive count")
    launcher = args.launcher.resolve(strict=True)
    binary = WORKLOAD["executable"](launcher)
    with binary.open("rb") as stream:
        digest = hashlib.file_digest(stream, "sha256").hexdigest()
    fixture = WORKLOAD["FIXTURE"].read_bytes()
    if hashlib.sha256(fixture).hexdigest() != WORKLOAD["SINE_SHA256"]:
        parser.error("unrecognized sine.blue")
    for sig in (signal.SIGTERM, signal.SIGINT):
        signal.signal(sig, WORKLOAD["terminate"])
    failed = False
    for index in range(1, args.count + 1):
        WORKLOAD["check_interrupt"]()
        try:
            row = run(launcher, fixture)
        except Exception as error:
            row = {"status": "failed", "stage": "session", "error": str(error)}
        print(json.dumps(dict(trial=index, cycles_requested=CYCLES, binary_sha256=digest,
                              fixture_sha256=WORKLOAD["SINE_SHA256"], **row)), flush=True)
        failed |= row["status"] != "ok"
    WORKLOAD["check_interrupt"]()
    return int(failed)


if __name__ == "__main__":
    sys.exit(main())
