"""Opt-in Linux first-edit study on a disposable host with software Vulkan.

python3 -I scripts/performance/linux-packaged-first-edit.py /opt/blue-beta/Blue --clean-crc32 2915074429 --marked-crc32 2413311760
Set VK_DRIVER_FILES as for linux-packaged-workload.py. Supply the independently
verified populated 1200x900 Score CRC32 values for this build and host,
both clean (zero flag pixels) and marked (44 flag pixels at 100% zoom).
Each block emits one prime and four measured JSON rows. Four blocks balance
position and predecessor. Neither a populated cache nor a sampled framebuffer
proves a cache hit or physical presentation.
"""

import argparse
import binascii
import hashlib
import json
from pathlib import Path
import runpy
import shutil
import signal
import sys
import tempfile

SCRIPT = Path(__file__).resolve()
WORKLOAD = runpy.run_path(str(SCRIPT.with_name("linux-packaged-workload.py")))
CONDITIONS = (("empty", "immediate"), ("empty", "settled"),
              ("prewarmed", "immediate"), ("prewarmed", "settled"))


def order(block):
    # Balanced Latin square. Every directed adjacent pair occurs once per four blocks.
    return [CONDITIONS[(block - 1 + offset) % 4] for offset in (0, 1, 3, 2)]


def frame_checks(dispatch, clean_crc, marked_crc):
    def clean(crc, pixels):
        return crc == clean_crc and pixels == 0

    def marked(crc, pixels):
        return crc == marked_crc and pixels == 44

    checks = {"marker": marked, "undo": clean, "redo": marked}
    if dispatch == "settled":
        checks["settled"] = clean
    return checks


def trial(launcher, request):
    dispatch, clean_crc, marked_crc, digest = json.loads(request)
    WORKLOAD["trial"](launcher, frame_checks=frame_checks(dispatch, clean_crc, marked_crc),
                      expected_sha256=digest)


def cache_evidence(cache):
    counts = WORKLOAD["cache_counts"](cache)
    digest = hashlib.sha256()
    for path in sorted(cache.rglob("*")):
        if path.is_symlink() or not (path.is_dir() or path.is_file()):
            raise ValueError("unexpected private cache entry")
        if path.is_file():
            digest.update(path.relative_to(cache).as_posix().encode() + b"\0")
            with path.open("rb") as stream:
                digest.update(hashlib.file_digest(stream, "sha256").digest())
    return dict(**counts, sha256=digest.hexdigest())


def launches(launcher, fixture, digest, clean_crc, marked_crc, block):
    root = Path(tempfile.mkdtemp(prefix="blue-first-edit-")).resolve()
    safe_to_remove = True

    def preserve_cache():
        nonlocal safe_to_remove
        safe_to_remove = False
        print(f"Private process group retirement unconfirmed. Preserving {root}", file=sys.stderr)

    try:
        prime = root / "0"
        conditions = [("prime", "immediate"), *order(block)]
        for position, (condition, dispatch) in enumerate(conditions):
            WORKLOAD["check_interrupt"]()
            cache = root / str(position)
            row = dict(block=block, position=position, mesa_cache=condition, dispatch=dispatch,
                       clean_crc32=clean_crc, marked_crc32=marked_crc, binary_sha256=digest,
                       fixture_sha256=WORKLOAD["SINE_SHA256"], stage="cache", status="failed")
            try:
                if condition == "prewarmed":
                    shutil.copytree(prime, cache, symlinks=True)
                else:
                    cache.mkdir()
                before = row["cache_before"] = cache_evidence(cache)
                if condition == "prewarmed" and before != seed:
                    raise ValueError("cache copy differs from prime")
                row["stage"] = "session"
                result = WORKLOAD["run"](launcher, fixture, script=SCRIPT, cache=cache,
                                         preserve_cache=preserve_cache,
                                         after_marker=json.dumps([dispatch, clean_crc, marked_crc, digest]))
                row.update(result)
                if row["status"] == "ok":
                    row["stage"] = "cache"
                    after = row["cache_after"] = cache_evidence(cache)
                    if not after["shader_files"]:
                        raise ValueError("no recognized Mesa shader payloads")
                    if condition == "prime":
                        seed = after
                    row["stage"] = "complete"
            except Exception as error:
                row.update(status="failed", error=str(error))
            yield row
            if row["status"] != "ok":
                break
    finally:
        if safe_to_remove:
            shutil.rmtree(root)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("launcher", type=Path)
    parser.add_argument("--blocks", type=int, default=4)
    parser.add_argument("--clean-crc32", type=int, required=True)
    parser.add_argument("--marked-crc32", type=int, required=True)
    args = parser.parse_args()
    if sys.platform != "linux" or not args.launcher.is_absolute() or args.blocks < 1:
        parser.error("requires Linux, an absolute installed path and a positive block count")
    crcs = (args.clean_crc32, args.marked_crc32)
    if not all(0 <= crc < 2**32 for crc in crcs):
        parser.error("expected an unsigned 32-bit CRC")
    if args.clean_crc32 == args.marked_crc32:
        parser.error("expected distinct clean and marked Score CRCs")
    if binascii.crc32(bytes(1200 * 900 * 4)) in crcs:
        parser.error("blank Xvfb screen cannot identify a populated Score")
    launcher = args.launcher.resolve(strict=True)
    if launcher.name != "Blue":
        parser.error("expected an installed Blue binary")
    with WORKLOAD["executable"](launcher).open("rb") as stream:
        digest = hashlib.file_digest(stream, "sha256").hexdigest()
    fixture = WORKLOAD["FIXTURE"].read_bytes()
    if hashlib.sha256(fixture).hexdigest() != WORKLOAD["SINE_SHA256"]:
        parser.error("unrecognized sine.blue")
    for sig in (signal.SIGTERM, signal.SIGINT):
        signal.signal(sig, WORKLOAD["terminate"])
    for block in range(1, args.blocks + 1):
        try:
            for row in launches(launcher, fixture, digest, *crcs, block):
                print(json.dumps(row), flush=True)
        except OSError as error:
            print(json.dumps(dict(block=block, status="failed", stage="cache directory",
                                  error=str(error))), flush=True)
            return 1
        if row["status"] != "ok":
            return 1
    WORKLOAD["check_interrupt"]()
    return 0


if __name__ == "__main__":
    sys.exit(main())
