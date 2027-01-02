"""Opt-in X11 acceptance of installed Blue decisions and Output on a disposable host.

python3 -IB scripts/performance/linux-packaged-input.py /opt/blue-test/Blue
Requires Python 3.11+, xvfb-run, Xvfb, xauth, dbus-run-session, xdotool, xclip, Mesa software
Vulkan via VK_DRIVER_FILES, a 1200x900 Xvfb and stock dark 100% layout.
"""
from pathlib import Path
import hashlib
import json
import runpy
import signal
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET

SCRIPT = Path(__file__).resolve()
ZOOM = runpy.run_path(str(SCRIPT.with_name("linux-packaged-zoom.py")))
R = ZOOM["ROLLBACK"]
W = R["WORKLOAD"]
X, require, wait = R["X"], R["require"], R["wait"]
CLEAN = W["project_title"](W["FIXTURE"].name)
DIRTY = W["project_title"](W["FIXTURE"].name, modified=True)
WARNING = ('warning · P-PPQ · /blueData/timeContext[1]/ppq[1] = "960"\n'
           'Historical PPQ 960 is redundant with the fixed tick resolution. '
           'Canonical save safely omits this redundant field.')
# Earlier installed builds stack the choices vertically.
EDGES = {"close": (424, 462, 500), "revert": (454, 492)}
FOCUS, NORMAL = "99d5ff", "6498d4"
# Right-aligned footer at 100% on the private display. Sample well inside
# each choice to allow for the measured width of "Don't Save".
FOOTER = {"close": (535, 627, 719), "revert": (635, 719)}
FILLS = ("172b49", "b1333a", "2463b8")
RING, BACKGROUND = "65adff", "0a101b"


def screen():
    data = Path("Xvfb_screen0").read_bytes()
    W["framebuffer"](data)  # validate format, stride and dimensions
    start = int.from_bytes(data[:4], "big") + 12 * int.from_bytes(data[76:80], "big")

    def color(x, y):
        offset = start + (1200 * y + x) * 4
        return data[offset:offset + 3][::-1].hex()

    return color


def highlighted(color, kind, index):
    return all(color(x, y) == (FOCUS if row == index else NORMAL)
               for row, y in enumerate(EDGES[kind]) for x in (510, 734))


def button_centers(color, kind, index):
    """Require a single matching layout and a single expected focus."""
    xs = FOOTER[kind]
    if index not in range(len(xs)):
        return None
    matches = []
    if highlighted(color, kind, index):
        matches.append(tuple((600, y + 16) for y in EDGES[kind]))
    # The file path can wrap. Locate the row by its two-unit focus ring
    # around a 32-unit button with two units of clearance on each side.
    for y in range(465, 521):
        if color(xs[index], y - 20) != RING:
            continue
        if all(color(x, y - 10) == FILLS[i]
               and all(color(x, y + dy) == (RING if i == index else BACKGROUND)
                       for dy in (-20, -19, 18, 19))
               for i, center in enumerate(xs) for x in (center - 16, center + 16)):
            matches.append(tuple((x, y) for x in xs))
    return matches[0] if len(matches) == 1 else None


def click(x, y):
    X("mousemove", str(x), str(y), "click", "1")


def observe_editor(app, dirty):
    # Observe only. Calling windowfocus here could mask focus loss on Cancel.
    title = DIRTY if dirty else CLEAN
    previous = None

    def matches():
        nonlocal previous
        ids = X("search", "--onlyvisible", "--pid", str(app.pid), search=True).split()
        if len(ids) != 1 or X("getwindowname", ids[0]) != title:
            previous = None
            return False
        pixels = ZOOM["flag_pixels"]()
        valid = ZOOM["matches"](pixels, 100) if dirty else pixels == 0
        stable = valid and previous == pixels
        previous = pixels
        return stable

    wait(app, matches, f"marker and title {title}")


def welcome(app):
    # Match PID and name together as the project title changes to Welcome.
    def visible():
        ids = X("search", "--all", "--onlyvisible", "--pid", str(app.pid),
                "--name", "^Blue$", search=True).split()
        if len(ids) == 1:
            X("windowfocus", "--sync", ids[0])
            return True

    wait(app, visible, "Welcome")


def decide(app, path, original, kind, actions, index):
    X("mousemove", "850", "350")
    if kind == "close":
        X("key", "ctrl+shift+w")
    else:
        click(19, 65)
        wait(app, lambda: screen()(104, 320) == "1e1e3a", "File menu")
        click(43, 321)
    wait(app, lambda: button_centers(screen(), kind, 0), f"{kind} Cancel focus")
    verify_file(path, original, False)
    centers = button_centers(screen(), kind, 0)
    require(centers is not None, f"{kind} lost Cancel focus")
    if actions == "click":
        click(*centers[index])
    else:
        for key in actions[:-1]:
            X("key", key)
        wait(app, lambda: button_centers(screen(), kind, index) == centers,
             f"{kind} choice {index}")
        verify_file(path, original, False)
        if actions[-1] == "overlap":
            X("keydown", "Escape", "keydown", "Shift_L", "key", "Tab",
              "keyup", "Escape", "keyup", "Shift_L")
        else:
            X("key", actions[-1])
    # The empty portion of the canvas returns to normal after Cancel or Revert.
    if kind == "revert" or index == 0 or actions in (("Tab", "Escape"), ("Tab", "overlap")):
        wait(app, lambda: screen()(520, 462) == "0d0d1a", "dialog dismissal")


def clipboard():
    result = subprocess.run(["xclip", "-selection", "clipboard", "-out"],
                            capture_output=True, timeout=3)
    return result.stdout.decode() if result.returncode == 0 else None


def warning_painted(color):
    # The first line is gold, with antialiased pixels against the Output background.
    pixels = (color(x, y) for y in range(640, 654) for x in range(11, 130))
    return any("c0" <= pixel[:2] and "90" <= pixel[2:4] and pixel[4:] <= "90"
               for pixel in pixels)


def copy_warning(app):
    X("key", "ctrl+shift+o")
    # The bottom dock keeps its extent when the Score above it changes height.
    wait(app, lambda: screen()(301, 620) == "1a1a2e", "Output controls")
    click(113, 620)  # Project Messages, beside Engine
    wait(app, lambda: warning_painted(screen()), "Project Messages text")
    require(clipboard() is None, "expected a fresh private clipboard")
    X("mousemove", "11", "647", "mousedown", "1", "mousemove", "129", "647",
      "sleep", "0.12", "mouseup", "1")
    X("key", "ctrl+c")
    wait(app, lambda: clipboard() == "warning · P-PPQ", "selected warning text")
    X("key", "ctrl+a", "ctrl+c")
    wait(app, lambda: clipboard() == WARNING, "complete project warning")


def verify_file(path, original, saved):
    if saved:
        W["verify_save"](ET.parse(path).getroot())
    else:
        require(path.read_bytes() == original, "project was overwritten")


def exercise(app, path, case, row):
    original = path.read_bytes()
    observe_editor(app, False)
    wait(app, lambda: screen()(52, 130) == "16213e", "transport painted")
    if case == "output":
        copy_warning(app)
        observe_editor(app, False)
        row["clipboard"] = ["warning · P-PPQ", hashlib.sha256(WARNING.encode()).hexdigest()]
    else:
        X("key", "ctrl+m")
        observe_editor(app, True)
        if case in ("cancel", "close", "revert"):
            kinds = ("close", "revert") if case == "cancel" else (case,)
            for kind in kinds:
                choices = [("Return",), ("space",), ("Escape",), "click"]
                if case != "cancel":
                    choices = [("Tab", "Escape"), ("Tab", "overlap")]
                for actions in choices:
                    row["stage"] = f"{kind} {actions}"
                    decide(app, path, original, kind, actions, int(case != "cancel"))
                    observe_editor(app, True)
                    verify_file(path, original, False)
                    X("key", "ctrl+z")
                    observe_editor(app, False)
                    X("key", "ctrl+shift+z")
                    observe_editor(app, True)
                    row["cancelled"].append([kind, actions])
            if case == "revert":
                row["stage"] = "confirm Revert"
                decide(app, path, original, "revert", ("Tab", "Return"), 1)
            else:
                X("key", "ctrl+z")
            observe_editor(app, False)
        else:
            index, actions = {
                "discard-click": (1, "click"), "save-click": (2, "click"),
                "discard-key": (1, ("Tab", "Return")),
                "save-key": (2, ("shift+Tab", "space")),
            }[case]
            decide(app, path, original, "close", actions, index)
            welcome(app)
    verify_file(path, original, case.startswith("save-"))


def trial(launcher, digest):
    result = {"cases": [], "cancelled": []}
    fixture = Path("sine.blue").read_bytes()
    failures = {}
    for case in ("output", "discard-click", "save-click", "discard-key", "save-key",
                 "cancel", "close", "revert"):
        try:
            result["stage"] = case
            data = fixture
            if case == "output":
                data = fixture.replace(b"<score>", b"<timeContext><ppq>960</ppq></timeContext><score>", 1)
            env, _ = R["profile"](case)
            path = Path.cwd() / case / "sine.blue"
            path.write_bytes(data)
            with R["opened"](Path(launcher), env, path) as app:
                require(R["digest"](Path(f"/proc/{app.pid}/exe")) == digest, "binary changed")
                require(path.read_bytes() == data, "project changed on open")
                exercise(app, path, case, result)
            verify_file(path, data, case.startswith("save-"))
            result["cases"].append(case)
        except Exception as error:
            failures[result["stage"]] = str(error)
    # Even a negative control completed the trial. Allow session services
    # to shut down normally before reporting failed assertions to the caller.
    result.update(status="ok", errors=failures, stage="complete")
    Path("result.json").write_text(json.dumps(result))


def main():
    if sys.platform != "linux" or len(sys.argv) != 2:
        sys.exit("Supply the absolute installed Linux path to Blue")
    launcher = Path(sys.argv[1])
    require(launcher.is_absolute() and launcher.name == "Blue", "absolute installed path required")
    binary = W["executable"](launcher.resolve(strict=True))
    digest = R["digest"](binary)
    fixture = W["FIXTURE"].read_bytes()
    require(hashlib.sha256(fixture).hexdigest() == W["SINE_SHA256"], "unexpected project")
    for sig in (signal.SIGINT, signal.SIGTERM):
        signal.signal(sig, W["terminate"])
    with tempfile.TemporaryDirectory(prefix="blue-input-mesa-") as cache:
        result = W["run"](binary, fixture, script=SCRIPT, cache=Path(cache).resolve(),
                          after_marker=digest)
    W["check_interrupt"]()
    if result.get("errors") and result["status"] == "ok":
        result.update(status="failed", stage="decisions")
    print(json.dumps(dict(binary_sha256=digest, fixture_sha256=W["SINE_SHA256"], **result)))
    return int(result["status"] != "ok")


if __name__ == "__main__":
    sys.exit(main())
