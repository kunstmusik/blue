"""Run only the delivered application, with no caller profile or service grants."""

import os
from pathlib import Path
import plistlib
import subprocess
import sys
import tempfile


def verify(app, version):
    if not app.is_absolute() or not app.is_file():
        sys.exit(f"Missing installed executable: {app}")
    if sys.platform == "darwin":
        with (app.parent.parent / "Info.plist").open("rb") as stream:
            info = plistlib.load(stream)
        short = version.split("-", 1)[0].split("+", 1)[0]
        icon = app.parent.parent / "Resources" / "blue.icns"
        beta = os.environ.get("BLUE_PACKAGE_TRACK") == "beta"
        identifier = "com.kunstmusik.blue.beta" if beta else "com.kunstmusik.blue.gpui"
        name = "Blue Beta" if beta else "Blue"
        build = version.replace("-beta.", "b") if beta else short
        if (info.get("CFBundleIdentifier") != identifier
                or info.get("CFBundleName") != name
                or app.parents[2].name != name + ".app"
                or info.get("CFBundleExecutable") != app.name
                or info.get("CFBundleShortVersionString") != short
                or info.get("CFBundleVersion") != build
                or info.get("CFBundleIconFile") != icon.name
                or icon.is_symlink() or not icon.is_file() or not icon.stat().st_size
                or info.get("CFBundleGetInfoString") != f"Blue {version}"):
            sys.exit("Incorrect installed Blue bundle metadata")

    print(f"Verifying delivered desktop: {app}", flush=True)
    for check in ("probe", "metadata", "project", "mismatch"):
        flag = "--blue-package-probe" if check == "probe" else f"--blue-package-verify-{check}"
        expected = "blue-package-probe-v1" if check == "probe" else f"blue-package-{check}-v1 {version}"
        with tempfile.TemporaryDirectory() as profile, tempfile.TemporaryDirectory() as scratch:
            env = {key: os.environ[key] for key in ("PATH", "SystemRoot") if key in os.environ}
            env.update(dict.fromkeys((
                "HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA", "XDG_CONFIG_HOME",
                "XDG_DATA_HOME", "XDG_CACHE_HOME", "XDG_STATE_HOME", "XDG_RUNTIME_DIR",
                "TMPDIR", "TEMP", "TMP",
            ), profile))
            command = [app, flag]
            if app.suffix == ".AppImage":
                # Only the outer runtime may leave extraction files. AppRun
                # restores the empty profile for Blue's temporary files too.
                env.update(APPIMAGE_EXTRACT_AND_RUN="1", BLUE_CHECK_APPIMAGE="1",
                           TMPDIR=scratch, XDG_RUNTIME_DIR=scratch)
                # The runtime forks AppRun. Bound its whole process group.
                command = ["timeout", "-k", "5", "60", *command]
            run = subprocess.run(command, cwd=profile, env=env, timeout=70,
                                 stdin=subprocess.DEVNULL, capture_output=True)
            if run.returncode or run.stdout != (expected + "\n").encode():
                sys.exit(f"{flag} failed ({run.returncode}): {run.stdout[:512]!r} {run.stderr[:512]!r}")
            if any(Path(profile).iterdir()):
                sys.exit(f"{flag} left files in the disposable profile")
            print(expected, flush=True)


if __name__ == "__main__":
    verify(Path(sys.argv[1]), sys.argv[2])
