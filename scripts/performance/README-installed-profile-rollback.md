# Verify desktop profile rollback

Use Python 3.11+ with SQLite and a disposable graphical session. Run on a local filesystem from the checkout containing the pinned fixtures. Verify both package identities and contents first. Supply two distinct trusted builds with their original resources. The probe opens normal windows and sends no desktop input. It launches the executable directly, bypassing Finder, shell associations and installer actions. Do not run it against a build that ignores Blue's profile overrides.

On Apple silicon, use the app bundles copied from the verified DMGs.

```sh
python3 -I scripts/performance/installed-profile-rollback.py "/path/older/Blue.app" "/path/candidate/Blue.app"
```

On Windows, use the two intact installed payload directories in an isolated test account or VM with a working graphical desktop.

```powershell
py -3 -I scripts/performance/installed-profile-rollback.py 'C:\Trials\Old\Blue.exe' 'C:\Trials\New\Blue.exe'
```

For Linux retain [the X11 rehearsal](linux-packaged-rollback.py). To run deterministic checks without packages or a display, use `python3 -I -B -m unittest discover -s scripts/performance -p 'test_*rollback.py'`.

## Disposable Windows installer rehearsal

After a trusted Develop push, select its numeric Actions run ID. Dispatch the read-only [Windows rollback workflow](../../.github/workflows/windows-rollback.yml) from `develop`.

```sh
gh workflow run windows-rollback.yml --ref develop -f run=RUN_ID
```

The job accepts a successful Windows installer job from a `kunstmusik/blue` Develop push, even if an unrelated job failed. Choose a revision newer than beta.8 with an unexpired tester EXE. The workflow verifies its commit-specific name and Actions digest and the [public beta.8 digest](../../openspec/specs/rust-development/evidence.md#phase-416--beta8-publication) before running either installer. A fresh hosted Windows VM installs Blue Beta and Blue Test side by side and runs the package checks before the four launches below. The VM owns both installations and is discarded afterwards. Do not run the installer wrapper locally.

Retain the run URL, source revisions, installer hashes and probe JSON from the job log. A failure to start a graphical desktop is an unqualified result. The workflow exercises profile upgrade and rollback between side-by-side packages. It does not replace an existing installation or test an account upgrade, graceful Windows Quit or Electron beta.7.

## What counts as a pass

Keep the JSON output with both package revisions and verify the two executable digests. Require exit zero and `status` equal to `ok`. Failed runs retain the temporary directory with application logs and report the failing stage. Inspect only that directory before disposing of it. Invalid command arguments or unreadable executables fail before creating a trial.

1. The previous desktop opens a copy of a digest-checked fixture with a relative WAV. A private home supplies a legacy dock layout and 110% preference. The separate legacy library contains an unsupported instrument under Archive. Verify the migrated bytes, one completed automatic batch, exact XML payload and six nodes. Preserve the pre-upgrade profile.
2. Seed 120% directly in this disposable profile and open the candidate. Verify the original library and migrated settings. With the desktop stopped, checkpoint the candidate working copy and require a successful WAL truncation. An abrupt exit may have left the initial schema in WAL. Leave the pre-upgrade backup untouched. A synthetic SQLite writer adds a folder and exits without closing its reader. Preserve the complete profile including WAL and SHM. A main-file-only control must still have six nodes.
3. Open a copy of the journal-bearing profile with the previous package. It must retain seven nodes and 120%. Independently restore the pre-upgrade profile to a new home. It must retain six nodes and 110%. Check preserved backups, legacy sources, project copies and WAV by digest.

Each launch opens identical project bytes under a distinct name. Blue must publish that new editable document at the head of its native Recents file. The probe must hold the startup coordinator write lock while the Libraries read lease blocks exclusive access. This excludes a transient lease held during failed startup. To avoid blocking atomic replacement on Windows, the probe waits for Recents to grow before reading its new entry and for the live lease before reading migration state. After shutdown both must be idle. On macOS the child handles SIGTERM and must return zero. On Windows the probe deliberately terminates its child process after readiness and records an abrupt exit. This does not test Windows Quit.

The trial redirects Blue settings, Libraries, legacy inputs, home and temporary paths. These overrides do not isolate OS-managed state. Use an isolated account for system-level qualification. The checks establish on-disk settings, XML and media preservation and repository startup. They do not measure rendered zoom, confirm folder visibility or decoding, perform interactive saves or recovery, interrupt a render, or install or downgrade system software. No project scripts or playback are requested.
