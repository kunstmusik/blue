"""Manual windows-rollback.yml only. Never install in a maintainer's profile."""

import json
import os
from pathlib import Path
import re
import runpy
import subprocess
import sys

HERE = Path(__file__).resolve().parent
PROBE = runpy.run_path(str(HERE / "installed-profile-rollback.py"))
require = PROBE["require"]
REPO = "kunstmusik/blue"
# Public Windows installer verified in rust-development evidence, Phase 416.
PREVIOUS = "3.0.0-beta.8"
PREVIOUS_REVISION = "33b2123489f02ed79b786b5047a01e378378b9d6"
PREVIOUS_SHA256 = "d512de3e8d2174709f974143a95da7a2baf90de8cf4faa933a6ed39a8b9ac4b5"


def candidate(run, jobs, artifacts):
    sha = run["head_sha"]
    require(run["event"] == "push" and run["path"] == ".github/workflows/develop.yml"
            and run["head_branch"] == "develop" and run["head_repository"]["full_name"] == REPO
            and re.fullmatch("[0-9a-f]{40}", sha), "expected a trusted Develop push")
    results = [j["conclusion"] for j in jobs if j["name"] == "installers / windows-x64"]
    require(results == ["success"], "missing successful Windows installer job")
    matches = [a for a in artifacts if re.fullmatch(
        rf"blue-windows-x64-3\.0\.0-beta\.[0-9]+-{sha[:12]}\.exe", a["name"])]
    require(len(matches) == 1 and not matches[0]["expired"], "expected one current installer")
    artifact = matches[0]
    require(re.fullmatch("sha256:[0-9a-f]{64}", artifact["digest"] or ""), "missing digest")
    return dict(name=artifact["name"], sha256=artifact["digest"][7:], revision=sha,
                run=run["id"], run_conclusion=run["conclusion"], installer_conclusion=results[0],
                artifact=artifact["id"])


def select(run_id):
    def api(endpoint):
        path = f"repos/{REPO}/{endpoint}"
        return json.loads(subprocess.check_output(["gh", "api", path], timeout=45))

    run = f"actions/runs/{run_id}"
    info = candidate(api(run), api(run + "/jobs?per_page=100")["jobs"],
                     api(run + "/artifacts?per_page=100")["artifacts"])
    compare = api(f"compare/{PREVIOUS_REVISION}...{info['revision']}?per_page=1")
    require(compare["status"] == "ahead", "expected a descendant of beta.8")
    print(json.dumps(info))
    Path("candidate.json").write_text(json.dumps(info), encoding="utf-8")
    with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as output:
        print("name=" + info["name"], file=output)


def install(folder, info, programs):
    previous = f"blue-windows-x64-{PREVIOUS}.exe"
    payloads = []
    for name, digest, product in ((previous, PREVIOUS_SHA256, "Blue Beta"),
                                  (info["name"], info["sha256"], "Blue Test")):
        installer = folder / name
        require(PROBE["digest"](installer) == digest, f"wrong digest for {name}")
        build = installer.stem.removeprefix("blue-windows-x64-")
        require(not (programs / product).exists(), "expected a fresh runner profile")
        payloads.append((installer, programs / product / build / "Blue.exe"))
    # Verify both packages before the first installation. NSIS refuses occupied destinations.
    for installer, binary in payloads:
        subprocess.run([installer, "/S"], check=True, timeout=120)
        version = binary.parent.name.removesuffix("-" + info["revision"][:12])
        subprocess.run([sys.executable, "-I", HERE.parents[1] / "apps/blue/packaging/verify-installed.py",
                        binary, version], check=True, timeout=300)
    return [binary for _, binary in payloads]


def exercise():
    info = json.loads(Path("candidate.json").read_text(encoding="utf-8"))
    folder = Path("installers").resolve()
    name = f"blue-windows-x64-{PREVIOUS}.exe"
    url = f"https://github.com/{REPO}/releases/download/v{PREVIOUS}/{name}"
    subprocess.run(["curl.exe", "-fsSL", "--retry", "2", "-o", folder / name, url],
                   check=True, timeout=120)
    print(json.dumps(dict(previous=name, previous_revision=PREVIOUS_REVISION,
                          sha256=PREVIOUS_SHA256, candidate=info)), flush=True)
    paths = install(folder, info, Path(os.environ["LOCALAPPDATA"]) / "Programs")
    result = subprocess.run([sys.executable, "-I", HERE / "installed-profile-rollback.py", *paths],
                            stdout=subprocess.PIPE, text=True, timeout=150)
    print(result.stdout, flush=True)
    row = json.loads(result.stdout)
    if result.returncode and "retained" in row:
        for log in Path(row["retained"]).glob("*.log"):
            print(log.name, log.read_bytes()[-4096:])
    result.check_returncode()
    require(row["status"] == "ok", "rollback failed")


if __name__ == "__main__":
    run_id = os.environ["BLUE_CANDIDATE_RUN"]
    require(sys.platform == "win32" and os.environ["BLUE_RUNNER_ENVIRONMENT"] == "github-hosted"
            and os.environ["GITHUB_EVENT_NAME"] == "workflow_dispatch"
            and os.environ["GITHUB_REPOSITORY"] == REPO and os.environ["GITHUB_REF"] == "refs/heads/develop"
            and re.fullmatch("[1-9][0-9]*", run_id), "expected a hosted Windows Develop dispatch")
    if sys.argv[1:] == ["select"]:
        select(run_id)
    elif sys.argv[1:] == ["exercise"]:
        exercise()
    else:
        sys.exit(__doc__)
