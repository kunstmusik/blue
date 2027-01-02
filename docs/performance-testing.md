# Application performance testing

## Rust and GPUI measurements

Use the [Rust guide](../rust/README.md#verification-and-local-measurements) for setup. Keep deterministic workloads in ordinary CI. Run these measurements only when requested on a controlled machine.

| Command from the repository root                     | Measured work                                                                                                                                     |
| ---------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------- |
| `pnpm rust:benchmark`                                | Development iteration, isolated build and edit scenarios. Keep logs under `rust/target/`.                                                         |
| `pnpm --dir rust/parity run measure`                 | WASM startup and timing after building the bindings.                                                                                              |
| `pnpm rust:measure-js`                               | JS load, save, generation, copies and disposal after `pnpm rust:verify`.                                                                          |
| [Desktop zoom probes](../apps/blue/README.md#checks) | Use the `zoom-probe` feature. Restart persistence, keyboard and display interaction, and activation-to-visible latency require separate evidence. |

Record revision, hardware, power and display settings, toolchains, workload, warmup, raw observations, failures and acceptance criteria with [development evidence](../openspec/specs/rust-development/evidence.md) or the affected capability. Do not infer current speed from a historical measurement or a passing test.

### Installed Linux first edit

Use a disposable Linux session with Xvfb, xdotool and software Vulkan. Inspect the populated `sine.blue` framebuffer at 1200×900 and 100% zoom before timing. Record its CRC32 and marker pixel count using the [workload probe](../scripts/performance/linux-packaged-workload.py) before and after Ctrl+M, then confirm Undo and Redo return the same respective frames. The [beta.8 values](../openspec/specs/rust-development/evidence.md#phase-425-installed-first-edit) apply only to that calibrated environment. The driver expects zero and 44 marker pixels.

Use the driver from the same revision as the build under test. The current
driver expects `Blue - sine.blue - [modified]` after an edit. To reproduce
the beta.8 measurement with its older asterisk title, extract the Phase 425
driver and fixture into a temporary directory.

```sh
replay=$(mktemp -d)
git archive 0b367410d scripts/performance rust/fixtures/sine.blue | tar -x -C "$replay"
export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
python3 -I "$replay/scripts/performance/linux-packaged-first-edit.py" /opt/blue-beta/Blue \
  --blocks 4 --clean-crc32 2915074429 --marked-crc32 2413311760 >first.jsonl
```

Keep every row, including cache preparation and failed launches. Compare the same input timing across cache conditions and total launch-to-marker time across all four conditions. A dirty window title can precede the sampled frame. Measure physical display latency separately.

## Electron and TypeScript measurements

Normal application and data tests verify behavior independently of host speed. Tests that
enforce elapsed-time, frame-rate, or delivery-rate budgets carry Vitest's native
`performance` tag. Normal Node and browser configurations filter that tag out;
dedicated configurations select it and run one file/worker at a time, without retries.
The `real-engine` tag further separates engine measurements from Node measurements.
See [Vitest test tags](https://vitest.dev/guide/test-tags).

Run performance measurements on a known desktop/reference machine when changing
performance-sensitive code, investigating a regression, or gathering release
acceptance evidence. They are opt-in and do not run on ordinary CI pushes or PRs.
Keep the machine, OS, runtime/browser versions, power mode, display configuration,
and workload consistent when comparing revisions. Run without competing builds or
other heavy applications, and retain each revision's reports before the next run
overwrites them. Recorded environment metadata aids diagnosis but does not make
uncontrolled machines comparable.

Mixed workloads use one local scenario function with two test entries: functional
and performance. Both exercise the same state changes and correctness assertions;
the performance command evaluates speed observations. This preserves large-fixture, pagination,
history restoration, ownership, and lifecycle coverage without duplicating fixtures.
Filtered cases appear as skipped in Vitest output; the dedicated runner checks the
selected performance cases separately and rejects missing/skipped measurements.

## Adding or changing tests

Keep correctness coverage in the default suite, including large fixtures, positive
acknowledgements, failure recovery, undo/redo, and exact audio/output equivalence.
Share a local workload function when the same scenario also measures speed. Tag
only its measurement entry `performance` (also `real-engine` when applicable), add
it to the appropriate explicit performance configuration, and update the runner's
expected case count and this inventory together. For a mixed behavior/speed case,
a timing-free entry must continue to assert the functional outcomes in ordinary CI.

Use fake clocks for debounce, scheduling, and timeout behavior, and deterministic
work/render counts for bounded work. Ordinary test timeouts are hang guards, not
responsiveness budgets. Investigate races and split oversized correctness matrices
into independent cases; moving a slow functional test out of CI loses coverage.
For each speed requirement, record the measured boundary and whether it is a
component proxy or an end-to-end user action. Keep its reference configuration,
sampling rules, raw evidence, and acceptance decision in the feature quickstart.

## Commands

Run from the repository root after installing and building `@blue/data` and
`@blue/engine-client` for app measurements. The data suite runs directly from source
after installing dependencies:

`pnpm test:performance` runs each package's `test:performance` script serially,
currently data and app Node measurements. It continues collecting other packages
if one fails and returns a failing exit status when any package fails. Browser
and engine measurements use the explicit commands below.

```sh
pnpm test:performance
pnpm --filter @blue/app test
pnpm --filter @blue/app test:browser
pnpm --filter @blue/app test:performance
pnpm --filter @blue/app test:performance:browser
pnpm --filter @blue/app test:performance:engine
pnpm --filter @blue/data test:performance
```

The performance runner resolves the pinned Vitest version from the workspace
installation. It runs **three fresh Vitest processes** in sequence, even when an
earlier round fails. Test, setup, and collection errors fail the command.
The meter comparison is evaluated once across all fixed pairs, while the other
performance cases retain their existing assertion semantics. Set
`BLUE_PERFORMANCE_ROUNDS=1` for a local diagnostic run; manual CI uses the default three.
This is fixed repetition, not retry-until-pass. Do not run other builds or test
commands concurrently with measurements.

Browser performance uses the Chromium version pinned by the installed Playwright
dependency. Install it with `pnpm --filter @blue/app exec playwright install chromium`
(add `--with-deps` on CI). The ordinary browser suite defaults to installed Chrome;
`BLUE_TEST_BROWSER_CHANNEL=chromium` selects Playwright's Chromium in CI.

Engine performance requires a built Blue Engine and a loadable **Csound 7** runtime.
Build the engine with `pnpm --filter @blue/engine-native build`. `BLUE_ENGINE_PATH`
may select an explicit engine binary and `LIBCSOUND_PATH` an explicit Csound library.
The dedicated suite sets `BLUE_RUN_REAL_ENGINE=1`. If the stock Csound probe
reports `csound.runtimeScoreHost=available`, the runner includes the Runtime Score
suite and requires six engine cases. When the build lacks the Csound 7 plugin
SDK or the selected library lacks a compatible public API, it runs the five
core cases and records `excluded-unavailable-host` in `measurements.json`.
Set `BLUE_REQUIRE_TRACKED_PERFORMANCE_ENGINE=1` to require all six cases.

## Measurement inventory

The runner checks that each round selects exactly eight app Node, four browser,
six engine (or five core engine when the Blue voice host is unavailable), or four data cases.
Update the inventory and expected counts together when adding/removing
a case. A Node timing check must carry `performance`; an engine timing check must
carry both `performance` and `real-engine`.

| Suite       | Cases and preserved budgets                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| ----------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Node (8)    | Opcode menu: every warm sample <50 ms; 500-node Custom menu <1 s; 500-node Code Repository React/JSDOM commit <2 s; 1,000-target score color patch <1 s; 600-UDO completion requests p95 <100 ms; 1,000-clip history coordinator commit/undo/redo p95 ≤200 ms; 10,000-item library browse/search/preview limits; 600 direct BlueX7 model edits p95 <100 ms.                                                                                                                                                 |
| Browser (4) | 64-strip meter FPS/interaction regression ≤20%; component-only history publication-to-paint p95 ≤200 ms; renderer history routing through two views p95 ≤200 ms plus injected-error handler ≤1 s; dense 64×256 pattern grid React commit <5 s.                                                                                                                                                                                                                                                              |
| Engine (6)  | 300-gate publication through applied echo <100 ms; real undo/redo with positive timeline and Blue Live readback p95 ≤250 ms; meter delivery ≥30 Hz with no gap ≥200 ms; stop request to meter reset <1 s; short-score startup/playback/natural reset <5 s; Runtime Score 48 kHz/64-frame native revision adoption, native 64-start submission, Csound initialization of those 64 voices, IPC publication through applied observation, off-thread preparation-to-application and edit-to-audio observations. |
| Data (4)    | Load 100 clips <500 ms; generate their CSD <200 ms; save 100 clips <100 ms; build/clone/save/load the 1,000-clip, 32-instrument, 128-parameter fixture <1,000 / <500 / <1,000 / <2,000 ms respectively.                                                                                                                                                                                                                                                                                                     |

The opt-in shared playback device workload has two fixture preparation cases
and four verification profiles, one for each rate and lifetime. Run eight
physical passes per profile. The verifier uses the negotiated device period,
physical callback timestamps and xruns, and native-frame anchors. Keep the
raw driver trace, native capture and stock render. Missing or unreliable
physical observations leave the profile inconclusive. [Shared playback device procedure](../specs/129-shared-score-clips-playback/quickstart.md#prepare-and-verify-the-packaged-workload)

For a diagnostic pass on a quantized Clip launch, set
`BLUE_SHARED_PLAYBACK_LAUNCH_TRACE_PATH` to an absolute JSONL path in that pass's
evidence directory. Start with a fresh path and preserve the trace with the
native and driver captures. Blue appends one record after a timed launch
request settles. `monotonicNs` measures time in the main process. Compare the
`prepare-start` and `prepare-end` values for binding preparation, `prepare-end`
and `dequeued` for the wait to publish, and `publish-start`, `publish-response`
and `publication-applied` for publication and adoption. Use `observedFrame`
and the reservation's `crossingFrame` and `crossingPass` to see where the
remaining time went. The native results include a reason for rejected commands.
An `accepted` trace records a successful launch request. Use the engine's
applied launch record and PCM captures to establish what played at the crossing.

The Runtime Score measurement enables `BLUE_RUNTIME_SCORE_PROFILE_BLOCKS=1` in its sidecar. The audio thread samples a monotonic clock around revision adoption and event submission. A separate timer runs from the first Blue instrument entry through the final initialization receipt in the same rendered block. The control thread emits the bounded records after playback joins. Each burst is scheduled 100 ms ahead and an init-rate Csound channel counts the actual starts. The ordinary correctness case runs the same count assertion.

All these budgets remain separate from ordinary test timeouts, which prevent hangs.
Deterministic work-count/render-count guards, fake-clock debounce/grouping tests,
and audio sample/duration/output equivalence remain in correctness testing.

Keep engine failure outcomes and canonical commit preservation in correctness
tests. For reporting latency, measure from failure determination to the relevant
renderer reporting boundary and state whether the measurement includes painting.

### Measure edits to a running mixer

The live mixer profile pairs the direct mixer with 48 active stereo effects
against the editable mixer with the same effects, project, and audio device.
Start from the repository root. The first command writes the original project,
stem, cold effect and direct CSD. The second checks a recorded device session.

```sh
export BLUE_LIVE_MIXER_DEVICE_PROFILE=1
export BLUE_LIVE_MIXER_DEVICE_EVIDENCE_DIR=/absolute/path/to/mixer-device-run
BLUE_LIVE_MIXER_DEVICE_MODE=prepare pnpm --filter @blue/app test:performance:engine
BLUE_LIVE_MIXER_DEVICE_MODE=verify pnpm --filter @blue/app test:performance:engine
```

The verifier reports steady-state performing-thread CPU separately from
physical callback p99, worst duration, missed deadlines, output gaps, and
edit timing. Preparing a project produces a **prepared** result. A passing
profile requires a complete device capture and stock-reference PCM comparison.
[Device workload and evidence format](../specs/130-live-mixer-effects/quickstart.md#physical-mixer-workload)

#### Routing workload

For the [routing matrix](../specs/132-dynamic-mixer-routing/contracts/parity.md),
use the mixer commands above with two additional environment settings.
Set `BLUE_LIVE_MIXER_ROUTING=1` to select the **benchmark** and
`BLUE_LIVE_MIXER_DEVICE_RATE=44100` or `48000`. Choose a fresh evidence
directory for each rate and build. These flags have no effect on Blue playback.

Use the mixer file layout with warmup `pair-0`, then `pair-1` through
`pair-8`. Record `direct`, `unchanged` and `interactive` in that order
for odd pairs and reverse the order for even pairs. Only the last named variant
receives edits. Keep the same 48 active inserts. In the existing `edits.jsonl`
receipt format add a `gesture` from the ordered list in `workload.json`.
Add Room, redirect the Post Send on instrument 1 to Room, route Room to
Shared Reverb, Undo, Redo, delete Room, then Undo the deletion. Preserve the
source-event log, frame order, native resources, CPU windows, driver traces
and Master PCM for each trial. The verifier compares unchanged routing against
direct steady CPU at 48 kHz and checks continuity and independent replay for
all three variants. Apply `workload/apply.orc` to instrument 1 during the
nested output change. This source revision multiplies the tone by unity so
the independent PCM reference remains valid. Capture one
[Orchestra receipt](../packages/blue-app/src/test-support/live-orchestra-device-evidence.ts)
as `apply.json` with gesture `apply`, the source SHA-256 and first eligible
frame. The request intervals must overlap on the same document and generation.

### Measure edits to a running Orchestra

Prepare the matched 44.1 and 48 kHz projects, each with two sources, 48 delay
inserts, held notes and repeating Clips. Use the same packaged build and
physical output for the unchanged and edited passes.

```sh
export BLUE_LIVE_ORCHESTRA_DEVICE_PROFILE=1
export BLUE_LIVE_ORCHESTRA_DEVICE_EVIDENCE_DIR=/absolute/path/to/orchestra-device-run
BLUE_LIVE_ORCHESTRA_DEVICE_MODE=prepare pnpm --filter @blue/app test:performance:engine
BLUE_LIVE_ORCHESTRA_DEVICE_MODE=verify pnpm --filter @blue/app test:performance:engine
```

Preparation writes a fixture in `workload/44100` and `workload/48000`, plus
the edit bodies, an instrument to import, the original disk CSD and a
manifest. The manifest fixes the project hash, the logical startup
reservations and the expected edit outcomes. Record Score, Clips and shared
playback separately in Render on Play and Always On. For each combination,
use `<rate>/<profile>/<lifetime>` with `score`, `clips` or `shared` and
`renderOnPlay` or `alwaysOn`. Store packaged build, Csound version,
plugin and driver information in `machine.json` next to the hardware
calibration. Use matched stereo at ksmps 64 with 512 frames and the smallest
supported device buffer. If the smallest equals 512, record the single
configuration once.

In each buffer folder save cold-start data as `cold-start.json` and the
separate warmup as `warmup.json`. Record eight measured passes in pairs,
alternating which member goes first. The first four folders are
`pass-1-unchanged`, `pass-2-edited`, `pass-3-edited`, and
`pass-4-unchanged`. Repeat the same order for passes five through eight.
Keep the driver clock and audio configuration fixed across the pairs.

On edited passes, import the cold instrument at address 3 and schedule a
new attack. Use the supplied one-shot Clip or add the corresponding p1 to
a future Score note. Apply the replacement to instrument 2 while the
initial sound is held. Try the invalid body and confirm it leaves the
replacement audible. Undo the rejected draft, then Undo and Redo the
applied edit. Retire address 3 and record one cancelled preparation. Record
an admitted mixer operation during the performance and allow all releases
to finish. Keep the matched steady CPU intervals for both members.

Each pass uses `observation.json`, `master.bluemast`, its
`.actions.json` sidecar and `driver.json`, with paths to the raw
observations and accepted project snapshots. Set
`BLUE_SHARED_PLAYBACK_CAPTURE_PATH` to the Master file and use the
existing native CPU window variables below. The callback trace needs
independent anchors at frame zero and the end of the native capture. On
macOS the AUHAL adapter can also check the captured device samples.

The packaged action sidecar records accepted Orchestra boundaries and
authored bodies. A qualified bench adapter must still supply raw preparation
timings, requested and accepted definition IDs, rejected and cancelled
requests, and the first eligible native block. Normalize those observations
to the `edits.json` receipt list described by
[`OrchestraDeviceEdit`](../packages/blue-app/src/test-support/live-orchestra-device-evidence.ts).
Record the actual source and mixer actions and any revised project snapshots
using the `Observation` fields of the
[verification workload](../packages/blue-app/src/main/live-orchestra.performance.test.ts).

The verifier compares the native master and a clean stock CSD sample for
sample from frame zero through the tail. It reports callback continuity,
deadline misses, edit timing, resource high-water marks and paired CPU
overhead. Fixture preparation reports **prepared**. Missing physical or
native observations leave the profile **inconclusive** and keep it outside
the qualified set.

#### macOS CoreAudio capture

Use an isolated Mac test session with built-in stereo output matching the
fixture rate (44.1 or 48 kHz). The converter locates independent anchors near
the first and last sound and checks all frames, including silent tails. This
fixture observes stock Csound's AuHAL through Blue's own test sidecar. Build
the recorder separately with Xcode. It has no application or installer
dependency. Use a locally built or already ad-hoc development sidecar. Keep
the release app and binaries signed as distributed.

```sh
xcrun clang -std=c17 -D_DARWIN_C_SOURCE -O2 -Wall -Wextra -Werror -dynamiclib \
  scripts/performance/coreaudio-auhal-observer.c -framework AudioToolbox \
  -framework CoreAudio -o /absolute/path/to/coreaudio-fixture.dylib
```

Create a temporary executable wrapper for the sidecar. Only the wrapper sets
the dyld environment variable. Launch the app with `BLUE_ENGINE_PATH` pointing
to the absolute wrapper path. Close other playback and leave the device in the
intended configuration for both trials.

```sh
#!/bin/sh
export DYLD_INSERT_LIBRARIES=/absolute/path/to/coreaudio-fixture.dylib
exec /absolute/path/to/blue-engine "$@"
```

Set the following variables for each fresh app process. Use a new trial
directory each time. Wait until after the steady CPU interval before making
the first Mixer edit, then keep playback running through the final tail. Let
the fixture finish and close the audio output before converting its capture.

```sh
export BLUE_COREAUDIO_FIXTURE_CAPTURE_PATH="$trial/coreaudio.trace"
export BLUE_LIVE_MIXER_CAPTURE_PATH="$trial/master.bluemast"
export BLUE_LIVE_MIXER_CPU_PATH="$trial/perform-cpu.json"
export BLUE_LIVE_MIXER_CPU_WINDOW=24576:73728
```

Convert the closed trial with this command.

```sh
node scripts/performance/convert-coreaudio-fixture.mjs "$trial"
```

The converter checks the callback clock against the measured output period and
hardware safety offset. It anchors the device's first and final covered
frames with independently matched float32 PCM windows and compares every
Master sample in between. The callback duration includes the observer's
bounded memory copy. At close, recent stock AuHAL fades queued output from
unity to zero. The converter verifies this curve sample for sample only at the
end of the final two render periods, and the deadline test still covers those
periods. Raw capture details separately record stock callback
duration and the added observer time. The calculated callback deadline is
the AUHAL output sample time minus the reported hardware safety offset. A
missed deadline, HAL overload, callback gap or confirmed PCM mismatch fails
the trial. A wrong device format or incomplete capture is inconclusive.

The observation's `rawThreadTrace` is `perform-cpu.json`, `cpuClock` is
`CLOCK_THREAD_CPUTIME_ID`, and `steadyThreadCpuNs` is the decimal difference
between the two captured CPU samples. Use their actual frame positions for
the steady interval. The performance verifier checks both raw files again.
Retain device/backend metadata, edit receipts, the source event trace and
resource observations with the trial. An instrumented trial identifies the
exact sidecar build used for measurement. Apply the packaged desktop and
cross-platform checks separately. [Apple AUHAL guide](https://developer.apple.com/library/archive/technotes/tn2091/)
· [Apple IO time semantics](https://developer.apple.com/documentation/coreaudio/audiodeviceioproc)
· [Apple overload notifications](https://developer.apple.com/documentation/coreaudio/audioobjectaddpropertylistenerblock)
· [Stock Csound close ramp](https://github.com/csound/csound/blob/1a2665f95a96996a24049d18a6bc7e8a24914693/InOut/rt_audio_fade.h)

## Results and interpretation

The workspace runner is `scripts/run-performance-tests.mjs`, shared by both packages.
App commands write `packages/blue-app/performance-results/<suite>/` (`node`, `browser`,
or `engine`); data measurements write `packages/blue-data/performance-results/data/`:

- `measurements.json`: package, tested revision, dirty-checkout flag, OS/architecture/CPU,
  Node/Vitest versions, browser version or engine/Csound probe, selected case results,
  raw metric samples, paired observations, and summaries for each round, plus an explicit verdict.
- `round-<n>.json`: Vitest's test report, including failures and filtered cases.
- `round-<n>.log`: complete output, including measurements recorded before budget
  assertions. A failing budget retains its measurements.

Metric labels state the measured boundary. The shared helper reports p50/p95 using
nearest rank (`ceil(p × n) - 1`), consistently across completion and history checks.
The opcode menu now records five warmups followed by 40 measured calls, enforcing
the existing 50 ms limit on the maximum. Existing cold/single-call workloads remain
single observations per fresh process; three observations do not establish a reliable
tail-latency distribution. Browser frame intervals and interaction batches are retained.

These measurements do not all establish user-visible acceptance. In particular:

- React/JSDOM and grid commit timings exclude browser paint.
- Library tests use in-memory SQLite and time service work, excluding renderer display.
- Direct BlueX7 model edits exclude engine acknowledgement and audible output.
- Coordinator timings exclude production view painting. Browser history uses a main
  stand-in, and error timing currently ends at the handler before toast paint.

The separate packaged verifier `pnpm --filter @blue/app verify:global-history`
continues to measure native Electron menu commands through painted restoration.
Specification acceptance on the supported reference setup remains authoritative;
lower-level measurements aid diagnosis and do not replace it. Follow-up measurement
work should address the remaining boundaries above, representative disk workloads,
and controlled platform baselines before selecting tight blocking gates.

## Paired meter comparison

Each fresh process collects four fixed pairs in AB, BA, AB, BA order, where A is
non-metering baseline and B is the metered fixture. Both phases mount the same
64-strip workload afresh, allow 250 ms of settling, warm the interactions, and
skip the first three animation frames. Setup is excluded. Each phase records all
frame intervals across at least 1,500 ms and five interaction batches, verifies
that real handlers ran, and tracks page visibility. The feeder runs only in the
metered phase, preserving the feature's telemetry cost.

Frame throughput is `frame interval count × 1,000 / sum(frame intervals in ms)`.
Frame-time medians and p95 values remain diagnostic data; their reciprocals are
not used as FPS. For each pair, calculate metered/baseline FPS and interaction-time
ratios. Evaluate the median of those ratios across all planned pairs (12 in the
standard three-round run). A valid comparison passes only when FPS ratio ≥0.8 and
interaction ratio ≤1.2, with no rounding or absolute-time escape. Every observation,
including isolated slow pairs, remains in the artifact.

Before applying that budget, require all planned baseline observations to satisfy
this initial environment-health policy:

- Both measured phases remained visible.
- Every baseline sustained at least 24 actual FPS.
- Each baseline's frame-time p95 is no greater than twice its median.
- Baseline throughput spread, `(maximum - minimum) / maximum`, is at most 20%
  across the planned pairs.

These conservative comparability rules are declared before collecting results;
they are not product responsiveness targets. An unhealthy baseline yields
**INCONCLUSIVE**, not a pass or a measured regression. No pairs are discarded to
obtain a favorable result. Candidate-only stalls do not invalidate the baseline
or excuse a regression. Missing pairs, incorrect order, invalid samples, skipped
performance cases, broken handlers, and setup failures remain errors. Inconclusive results
require follow-up on stable, controlled reference hardware before acceptance.

The browser test itself collects observations and asserts functional behavior;
use `test:performance:browser` to obtain the aggregate performance verdict.
`measurements.json` and the GitHub job summary distinguish PASSED, FAILED,
INCONCLUSIVE, and ERROR. A failed budget or test/collection error exits nonzero.
An inconclusive run exits successfully **as collection**, emits a warning, and
explicitly does not establish performance acceptance. The CI job is named
“Measurement collection” to reflect this distinction. A green collection check
alone is insufficient for release performance sign-off.

## CI policy

Ordinary PR validation continues to run workspace correctness tests, lint, builds,
packaging, and smoke checks across Windows, macOS, and Linux. The separate
`.github/workflows/browser-correctness.yml` runs the full browser correctness suite
on Linux for PRs to develop/main and develop pushes. Both normal test configurations
exclude the tagged performance cases; deterministic tests of the measurement and
verdict helpers remain part of ordinary correctness testing.
The data package's default configuration also excludes its tagged speed cases,
including when invoked by root `pnpm test`.

`.github/workflows/performance.yml` supports **manual dispatch only**. Use it for
targeted cross-platform investigation. The default collects [six Rust desktop
probes](../openspec/specs/rust-development/evidence.md#phase-337-workload-and-audio-diagnostics)
on Windows, macOS and Linux. These use debug builds and simulated windows.
Each target performs three warmups and records 20 samples per operation on dense,
syzygyr and tapePiece projects. Download the raw logs for the selected run and
check for incomplete results before comparing samples. No timing threshold runs
on a hosted machine.

On `develop`, select `windows_render_cancellation` to run only the
[offline cancellation trials](../scripts/performance/render-cancellation.py)
on Windows Server 2022. This overrides both other switches. Check that the
job ran and inspect the `render-cancellation-windows` artifact even on failure.
Each trial uses its own temporary profile, simulated GPUI input and real engine.
The original click helper can miss the end of short renders. Check reported
progress, worker observation, child reaping and retry audio separately.
See the [measurement boundaries](../openspec/specs/rust-development/phase406-audio.md).

After the five original series, five more use the 64-frame project and locate
Cancel on the rendered frame after the trigger. The names `both`, `before`,
`between` and `neither` specify when the simulated executor runs until idle
before release. The two possible waits occur before button lookup and between
mouse down and mouse up. All four dispatch each event in a separate GPUI
update. Compare `neither` with `batched`, which keeps both waits off and sends
both events in one update. Use `batched` for immediate simulated cancellation
with a live button lookup. The original helper remains a separate control.
Read `exchange-dispatch` as lookup start/end, down
start/end and up start/end in microseconds from the same origin as the other
rows. The request must happen during release. A missed window still fails the
study, even if the destination and retry checks pass. This measures test
dispatch with no human dwell time.

Run `python -B scripts/performance/test_render_cancellation.py` to test the
observation checks without an engine. The desktop checks run these synthetic
cases on Ubuntu. For each retry in a passing series, the driver checks the reported speed against
the rendered frame count at 48 kHz divided by the elapsed seconds from retry
to publication. It rejects nonfinite, nonpositive or inconsistent rates.
This checks the calculation and imposes no minimum render speed.

Select `windows_score_comparison` to replace the debug matrix with a single
Windows Server 2022 job. It builds two pinned revisions with the release profile,
then runs the same three Generated CSD cases in before, after, after, before order.
Keep `include_reference` off for this comparison alone. The [driver](../scripts/performance/score-comparison.py)
records toolchain and executable identities, per-process logs and a paired
`results.csv` in the Score comparison artifact. Check the job result before
using the artifact. A failed run may have partial logs. Compare the same panel,
study and action within each pair. Times are in microseconds and include
simulated frame work in the total. See the [Score study](../openspec/specs/rust-development/evidence.md#phase-358e-optimized-score-comparison)
for the pinned inputs and limitations.

Current builds measure Score edits, Undo and Redo without a dockable CSD editor.
The comparison driver pairs these samples with historical Score samples where
the generated editor was hidden. For mixed revisions the CSV includes command
and total times, omitting the old pane refresh interval.

The pinned historical Windows job also passes `--panel-order` to compare range edits with
Generated CSD visible, with and without preceding Score edits. Use only disposable
pinned checkouts for this mode. It temporarily instruments the identical ignored
Rust test in each checkout before building. Both conditions start by opening
Score. Compare `direct-N` and `score-first-N` for each of four blocks, and
`tapePiece-1` with its full-suite counterpart. Build and panel order reverse
on alternate blocks. Each folder contains fresh-process logs and its own CSV.

Select `include_reference` to also collect serial Electron Node, TypeScript data
and Chromium measurements on all three platforms, plus real-engine measurements on Linux
with stock Csound 7.0.0. The runtime-only CI install follows the SDK-free build, so
the job collects five core cases and records `excluded-unavailable-host`. The workflow
uploads observations and job summaries. Node failure does not suppress browser observations.
There is no scheduled performance collection.

Hosted-runner measurements are diagnostic evidence, not the reference for release
performance acceptance. Shared hosted runners can remain noisy despite serial
execution. Collection errors and measured failures remain visible; inconclusive
comparisons receive explicit warnings and verdicts. A green collection status does
not replace a passing measurement on controlled reference hardware. Performance
collection is not a required branch check; this change does not modify GitHub
branch protection or product performance budgets.

## Data measurement boundaries

The data suite shares workloads between default correctness tests and opt-in
measurements. Preserve the model, count, CSD, clone, and XML round-trip
assertions in the default suite. Timed cases measure load, generation, save,
and the large fixture's build, clone, save, and load as separate observations.

These are cold observations per process after module and fixture setup.
Exclude intervening correctness assertions from the operation boundary.
Use the controlled reference configuration for acceptance. These measurements
cover model work, while painted UI, engine, and audible latency require their
own measurements.

## External engine test runtime

The engine CI job downloads the official
[Csound 7.0.0 Linux minimal runtime](https://github.com/csound/csound/releases/tag/7.0.0)
only into the runner's temporary directory, with SHA-256
`f74e897cbd1f266d85aaa0dc9d331dfb8fe4b976d8724b44aefe7eb5f4f6a43f`.
Csound's [COPYING](https://github.com/csound/csound/blob/7.0.0/COPYING) supplies its
LGPL-2.1 terms. The runtime is used as an external test dependency, is not bundled
into Blue or copied into observation artifacts, and does not change release inventories.
