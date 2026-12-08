# Validate live mixer editing

## Reproduce the existing evidence now

From the repository root, use a stock **double-precision Csound 7** library and its matching plugins. Set `CSOUND_LIB` to the native shared-library path. The [probe guide](probes/README.md) includes the fixture inputs, prerequisites, commands, hashes and negative controls. The two probes are independent of a Spec 130 application build.

```sh
pnpm --filter @blue/data build:cjs
probes=specs/130-live-mixer-effects/probes
probe_dir=$(mktemp -d)
node "$probes/make-send-project.cjs" "$PWD" "$probe_dir"
CSOUND7RC='' python3 "$probes/send-null.py" "$probe_dir/generated.csd" "$CSOUND_LIB"
CSOUND7RC='' python3 "$probes/cold_probe.py" "$CSOUND_LIB"
```

Expect exact matches for **3,088 stereo frames** during reorder/restore and **1,536 stereo frames** during cold insertion. Wrong order, wrong tap and resetting the echo must be detectable. Inspect the reported first differing frame. These results establish feasibility on the tested builds.

## Exercise the implemented feature

These are acceptance steps for the future implementation. Use a saved project with two sources feeding separate strips, a feedback delay and waveshaper straddling a send, a return with reverb, and an independent Master delay. Include a short impulse, a sustained note, an automated control and a looping clip, so resets, timing gaps and wrong bindings are audible. Start from the saved baseline for each row.

| Check | Action | Expected observation |
| --- | --- | --- |
| Score | During ordinary Score playback, move a waveshaper across a send while an echo rings. Use Push Up/Down and drag. Repeat using the whole-CSD path and an eligible Runtime Score project, including a first insertion into an initially empty chain. | The send changes once at the applied block. Track playhead, long note, unrelated reverb, Master and meters continue. Moving it back restores order with the same ringing echo. |
| Clips | Launch a looping Clip. Insert a previously unused library effect, duplicate it, change one copy's control, then cut it. Repeat while a different clip launch is queued. | Immediate edit after preparation, independently controlled copies, clean removal and intact clip phase. The launch still occurs on its original musical boundary. |
| Shared session | Play Score and Clips on different Tracks, move an insert across Pre/Post and across strips, then Undo. Repeat during a scheduled handoff using both audio lifetimes. | One active owner, correctly metered routes, no doubled signal, silent block or device reopen. Moving or restoring an effect does not reset the other Track. |
| Tails | Excite a delay, remove it upstream of a send, then inject a second impulse. Use a delay with an initially silent gap, a nonlinear downstream insert, adjacent removals and feedback that persists beyond 10 seconds. Undo during the drain, during the final fade and after expiry. | New input bypasses the removal. Old echoes reach the expected return and Master once. Surviving DSP keeps its state. The cap and fade end at the specified sample. Undo uses the original owner only until retirement. |
| History and file | Perform add → move → remove and traverse Undo/Redo. Save while an edit is pending, and after a deliberately unapplicable edit. Reopen and inspect the file. Exercise Cut/Paste, duplicate, cross-strip drag, a cancelled drop and a no-op. | One semantic entry per committed gesture, saved baseline and dirty state are accurate, settings and automation follow the correct instance. Save records the authored chain. Fresh playback starts with fresh processor histories. |
| Failure and lifecycle | Reject a malformed definition, a failing global initializer and a request over capacity. Issue Undo/Redo during preparation, Stop with Audio On retained, then Audio Off, device loss or project switch. Keep the rejected change authored and apply a separate valid move. Then correct or Undo the rejected group. With Always On parked, edit before resuming Score or Clips. | A valid independent move sounds even while the prior rejection remains. The next Play in the parked project uses the adopted mix without recompiling or moving the clock. No normal “Playback failed” or reopen warning for a successful edit. Diagnostics identify actual failures. Late completions and control writes cannot reach any subsequent owner. |
| Layout | Put the first stereo-generating effect on a mono Track, move/remove the last one, and include a stereo tail at the switch. Repeat on existing supported wider outputs and a deliberately incompatible effect. | Correct pan law, channel order, per-strip/return/Master meters and fresh Disk parity. An incompatible edit leaves existing playback intact. |

## Run the shipping-path comparisons

1. Capture native-precision output before conversion to the device. Record build and Csound/plugin versions, sample precision, sample rate, `ksmps`, device buffer, `0dbfs`, initial project, input/automation and source event order. Use deterministic source fixtures, seeds and media.
2. First compare an unchanged session and a new session after save/reopen with the ordinary direct Disk CSD. Next perform edits and record every applied frame, sequence and payload. Independently replay those operations in one stock standalone, score-controlled CSD with explicit processor and send calls. Include the full tail window. Check all channels, total frame count and first difference without alignment shifts or tolerance.
3. Include the existing frame-384/960 reorder, cold insertion and failure, a one-block-late transition, wrong send tap, reset delay, duplicate tail and wrong control owner. Verify the negative cases really diverge. Keep deterministic acceptance in ordinary CI on supported desktop platforms. Missing Csound, an absent plugin or an empty comparison is an unverified case.
4. Use fake clocks and resource counters to exceed the available slot count many times over sequential add–remove–drain cycles, with distinct cold definitions as well as repeated presets. Show that occupied resources, definitions and mailboxes stay bounded and that a new edit succeeds after reclamation. Also fill the pool with still-draining effects, decline one edit, let a tail finish, then add again.

Use these workspace commands once the implementation tasks have registered the new suites. The repository's native package and [performance guide](../../docs/performance-testing.md) describe the engine build and physical test environment.

```sh
pnpm --filter @blue/engine-native build
pnpm --filter @blue/engine-native test
pnpm --filter @blue/engine-native test:integration
pnpm --filter @blue/data test
pnpm --filter @blue/engine-client test
pnpm --filter @blue/app build:main
pnpm --filter @blue/app test
pnpm --filter @blue/app test:browser
pnpm --filter @blue/data docs:api
pnpm test
pnpm lint
git diff --check
```

## Physical device acceptance

Use the packaged Blue application with its matching shipping engine on macOS, Windows and Linux and a real output device. After T037, run `pnpm --filter @blue/app test:performance:engine` with `BLUE_ENGINE_PATH` selecting the same engine and `LIBCSOUND_PATH` selecting the tested stock library. Exercise actual Mixer gestures through the packaged app as well. Run device-capable ordinary whole-CSD Score, standalone Clips and opted-in shared Score/Clips where admitted. Cover active Render on Play, active Always On and an edit while Always On is parked followed by Play. Record each path's negotiated capability. Exercise a null-only Runtime Score profile in deterministic native acceptance and label it as such. Measure callback entry/exit at the actual device boundary; timing the internal Csound control-block loop alone cannot establish SC-004. Use the same machine and device settings for each paired direct/interactive measurement. Record native backend, buffer sizes actually opened, CPU, OS, library build, project revision and run order. Pair 48 active stateful inserts with the direct mixer at 48 kHz/`ksmps=64`. Replay a fixed add/reorder/remove/Undo/Redo sequence with another reverb ringing. Repeat at a 512-frame callback and the smallest supported buffer in the declared configuration. Include the historically measured 44.1-kHz/512-frame configuration for comparison where supported.

Measure paired steady-state CPU difference as percentage points of one performing core. Separately log request-to-ready and ready-to-applied frame delay, callback p99 and worst elapsed time, device overload/dropout counters, output timestamp continuity, native memory high-water and live-versus-reference PCM. Warm up, run alternating paired trials on the controlled host and archive raw observations. Require the [specification's acceptance thresholds](spec.md#success-criteria), including zero missed deadlines through the active edits. Hosted CI can verify correctness and package builds. An absent device, inadequate workload, unmatched profile or inconclusive timing leaves that platform's physical check open.

### Physical mixer workload

The performance runner selects this workload with `BLUE_LIVE_MIXER_DEVICE_PROFILE=1`.
Set `BLUE_LIVE_MIXER_DEVICE_EVIDENCE_DIR` to an absolute directory.
Use `BLUE_LIVE_MIXER_DEVICE_MODE=prepare` to write `workload/fixture.blue`,
`stem.wav`, `cold-crossfeed.xml`, `direct.csd` and their workload manifest.
Open a working copy of the fixture beside its stem. Keep the prepared originals
for reference replay. Use `BLUE_LIVE_MIXER_DEVICE_MODE=verify` after capture.
Both modes use `pnpm --filter @blue/app test:performance:engine`. The report is
written under `packages/blue-app/performance-results/live-mixer-device/`.

The fixture has 48 enabled stereo processors across eight Pre and Post chains,
including a shared reverb. Use the same 48 kHz device and 64-frame control
period on both sides of each pair. After a steady interval with at least one
second of recorded performing-thread CPU time coverage, perform these five
edits during the interactive pass. Leave the original chain sounding in the
direct pass.

1. On Orchestra strip **1**, move **Delay 2.3** down across the **Shared Reverb** Send.
2. Insert the supplied **Cold crossfeed** effect at the start of Master Pre.
3. Remove **Delay 1.1** from Orchestra strip **1** Pre.
4. Undo before its 10-second retirement deadline.
5. Redo and capture through at least 10 seconds after the applied removal.

For each of `score`, `clips` and `shared`, test `renderOnPlay` and `alwaysOn`.
Use 512 frames and the smallest supported physical buffer. Run four pairs at
each buffer, alternating direct-first and interactive-first. During setup for
Always On, also move an effect while parked and verify its placement at Play.
The direct pass uses ordinary stock effect calls with the same source events.
The interactive pass uses the packaged Blue and its matching sidecar. Point
`BLUE_LIVE_MIXER_CAPTURE_PATH` at `master.bluemast` and
`BLUE_LIVE_MIXER_EDITS_PATH` at a fresh `edits.jsonl` in the interactive
trial directory. Preserve the native master in both variants.

Use directories of the form
`<profile>-<lifetime>/<buffer>/pair-1/{direct,interactive}/`.
Put the actual device, backend, host, smallest buffer, build, installer hash
and adapter calibration in the profile's `profile.json`. Each trial contains
`observation.json`, native master, raw performing-thread and resource traces,
source transport events and `driver.json` with two frame anchors. The typed
format and evidence validations are in the [device verifier](../../packages/blue-app/src/main/live-mixer.performance.test.ts)
and the [driver reader](../../packages/blue-app/src/test-support/device-performance-evidence.ts).
The verifier independently replays authored operations, input and actual
effective frames using stock Csound in a clean directory. It compares every
captured channel, reports CPU, deadlines and resource observations and leaves
missing or invalid device evidence open. [Performance guide](../../docs/performance-testing.md#measure-edits-to-a-running-mixer)

Spec 129 initially kept the old mixer graph sounding after an effect edit.
This feature's qualified edit path supersedes that restriction for effects.
Blue Live and Disk retain their existing lifecycles.
