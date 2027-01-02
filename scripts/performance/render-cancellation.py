"""Run the opt-in desktop cancellation trials with a provisioned engine."""

import hashlib
import json
import math
import os
from pathlib import Path
import platform
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
APP = ROOT / "apps/blue"
PREFIX = "workbench::offline::tests::authoring::exchange::lifecycle::"
DISPATCH = {f"{case}_64": f"{case}64" for case in ("both", "before", "between", "neither", "batched")}
TRIALS = {
    "original_64": "original64",
    "prelocated_64": "prelocated64",
    "stacked_64": "stacked64",
    "and_render": "disk",
    "at_progress": "progress",
    **DISPATCH,
}
PAIRS = [("warmup" if i < 3 else "measured", str(i)) for i in range(23)]


def test_name(name):
    module = "dispatch::" if name in DISPATCH else ""
    return f"{PREFIX}{module}desktop_exchange_cancel_{name}"


def build():
    messages = subprocess.check_output(
        ["cargo", "test", "--no-run", "--bin", "Blue", "--locked", "--message-format=json-render-diagnostics"],
        cwd=APP, encoding="utf-8")
    binary, = (Path(m["executable"]) for m in map(json.loads, messages.splitlines())
               if m.get("executable") and m["target"]["name"] == "Blue" and m["profile"]["test"])
    return binary


def validate(name, result, samples):
    if f"test {test_name(name)} ... ok" not in result.splitlines():
        raise ValueError("Missing exact passing test")
    kind = TRIALS[name]
    records = [line.split(",") for line in samples.splitlines() if line.startswith("exchange-")]
    for row in records:
        if row[0] in ("exchange-missed", "exchange-failed"):
            raise ValueError(",".join(row))

    def rows(tag, size):
        series = [row for row in records if row[0] == "exchange-" + tag]
        if ([tuple(row[1:3]) for row in series] != PAIRS
                or any(len(row) != size for row in series)):
            raise ValueError(f"Incomplete or out-of-order {tag} observations")
        return [row[3:] for row in series]

    trials = rows(kind, 15)
    if name in DISPATCH:
        dispatches = rows("dispatch", 9)
    elif any(row[0] == "exchange-dispatch" for row in records):
        raise ValueError("Unexpected dispatch observations")
    if kind != "disk":
        thresholds = rows("threshold", 10)
        retirements = rows("retirement", 7)
    for i, row in enumerate(trials):
        (command, trigger, request, returned, cleanup, delay, retry,
         published, released, duration, frames) = map(int, row[:-1])
        if (not 0 <= command <= trigger <= request <= returned <= cleanup <= retry
                <= published <= released or delay != cleanup - request
                or duration != published - retry or duration <= 0
                or frames != (192001 if kind == "progress" else 192064)):
            raise ValueError(f"Invalid retry or timestamps at pair {i}")
        try:
            speed = float(row[-1])
        except ValueError as error:
            raise ValueError(f"Invalid retry throughput at pair {i}") from error
        # The producer reports 48 kHz audio seconds per elapsed second as f64.
        expected_speed = (frames * 1_000_000) / (48_000 * duration)
        if not (math.isfinite(speed) and speed > 0
                and math.isclose(speed, expected_speed, rel_tol=1e-12)):
            raise ValueError(f"Invalid retry throughput at pair {i}")
        if kind == "disk":
            continue
        start, audio, before, through, click, sent, done = map(int, thresholds[i])
        release, observed, reaped, kill = retirements[i]
        if ((start, sent, done) != (trigger, request, cleanup)
                or not 200000 <= audio <= before <= through < 4000000
                or bool(release) != (kind == "prelocated64" or name in DISPATCH)
                or kill not in ("true", "false")):
            raise ValueError(f"Invalid cancellation window at pair {i}")
        dispatch = int(release) if release else click
        if name in DISPATCH:
            lookup, located, down, pressed, up, released_event = map(int, dispatches[i])
            if (up != dispatch or not click <= lookup <= located <= down <= pressed
                    <= up <= request <= released_event <= returned):
                raise ValueError(f"Invalid dispatch timestamps at pair {i}")
        # The worker may see cancellation before Job records the request or after reap.
        if (not trigger <= click <= dispatch <= request
                or not dispatch <= int(reaped) <= cleanup
                or (observed and not dispatch <= int(observed) <= cleanup)):
            raise ValueError(f"Invalid retirement at pair {i}")


def run(binary, out, name):
    with tempfile.TemporaryDirectory() as scratch:
        env = os.environ.copy()
        for key in ("HOME", "APPDATA", "LOCALAPPDATA", "USERPROFILE", "TMPDIR", "TMP", "TEMP",
                    "XDG_CONFIG_HOME", "XDG_CACHE_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME",
                    "BLUE_VERIFY_USER_DATA_PATH", "BLUE_LIBRARY_LEGACY"):
            path = Path(scratch) / key
            path.mkdir()
            env[key] = str(path)
        env.update(CSOUNDRC="", CSOUND7RC="",
                   CSOUND_LIBRARY_PATH=env["LIBCSOUND_PATH"])
        results = out / f"{name}.txt"
        samples = out / f"{name}.log"
        with results.open("wb") as stdout, samples.open("wb") as stderr:
            trial = subprocess.run(
                [binary, "--ignored", "--exact", "--nocapture", "--test-threads=1", test_name(name)],
                cwd=APP, env=env, stdout=stdout, stderr=stderr, timeout=300)
        output = results.read_text(encoding="utf-8", errors="replace")
        log = samples.read_text(encoding="utf-8", errors="replace")
        print(output, flush=True)
        for line in log.splitlines():
            if line.startswith("exchange-"):
                print(line)
        trial.check_returncode()
        validate(name, output, log)


def main():
    out = Path(os.environ["RUNNER_TEMP"]) / "render-cancellation"
    out.mkdir()
    with (out / "metadata.txt").open("w", encoding="utf-8") as metadata:
        print(platform.platform(), file=metadata)
        for cmd in (["git", "rev-parse", "HEAD"], ["rustc", "-vV"]):
            print(subprocess.check_output(cmd, cwd=APP, text=True), file=metadata)
        for key in ("BLUE_ENGINE_PATH", "LIBCSOUND_PATH"):
            path = Path(os.environ[key])
            if not path.is_absolute() or not path.is_file():
                raise ValueError(f"{key} must point to an existing file by absolute path")
            print(key, hashlib.sha256(path.read_bytes()).hexdigest(), file=metadata)

    binary = build()
    failures = []
    for name in TRIALS:
        try:
            run(binary, out, name)
        except (subprocess.CalledProcessError, ValueError) as error:
            print(name, error, flush=True)
            failures.append(name)
    if failures:
        raise SystemExit(f"Failed cancellation series: {failures}")


if __name__ == "__main__":
    main()
