# Validation Quickstart: Runtime Score Scheduling

Use this guide after implementation to collect acceptance evidence for [the specification](spec.md). Current package commands below are real entry points. Scheduler fixtures, tracked-library cases and status controls must be added with the implementation.

## Setup

Work from the repository root. Use the versions pinned by the workspace and a supported operating system. Prepare one verified unextended Csound 7 library and one qualified build with the tracked extension. Select the library explicitly with `LIBCSOUND_PATH` for real-engine runs. Record the build revision, library architecture and numeric ABI, engine binary, sample rate, control-block size and device/buffer settings. The unextended library remains the compatibility fixture.

```sh
pnpm install --frozen-lockfile
pnpm --filter @blue/engine-native build
pnpm --filter @blue/data build
pnpm --filter @blue/engine-client build
```

## Correctness suites

Run the affected suites first, then workspace checks. Keep fake clock, fake host and canonical-history regression scenarios in ordinary CI. Run the real Csound integration suite once against each explicit library. The qualified run must exercise and pass the tracked cases. The unextended run must prove the fallback and identify extension-only cases as unavailable by design. A skipped or missing qualified case does not count as acceptance.

```sh
pnpm --filter @blue/data test
pnpm --filter @blue/engine-client test
pnpm --filter @blue/engine-native test
pnpm --filter @blue/app test
pnpm --filter @blue/app build:main
pnpm --filter @blue/app typecheck:renderer
pnpm --filter @blue/data docs:api
pnpm test
pnpm lint
git diff --check
```

```sh
LIBCSOUND_PATH=/absolute/path/to/unextended/library pnpm --filter @blue/engine-native test:integration
LIBCSOUND_PATH=/absolute/path/to/qualified/library pnpm --filter @blue/engine-native test:integration
LIBCSOUND_PATH=/absolute/path/to/qualified/library pnpm --filter @blue/app dev
```

| Case | Procedure and expected outcome |
| --- | --- |
| **Timing and transport** (FR-001–003, SC-001) | Use a finite qualified PianoRoll fixture with known reference onsets, equal-time notes, tempo/meter changes and keyed automation. Compare prepared events and static output before playback. Play from a nonzero position, seek, pause/resume, and play a half-open range for at least 100 passes. Include a wrap that falls between block boundaries and a fractional-frame loop length. Check actual native/audio onset is never early and falls within one documented quantum, applied state matches automation, and pass counts and endpoints are exact. Test a non-looping endpoint, an empty range and a fresh Play after drain. |
| **Release at wrap** (FR-002, FR-004, SC-001) | On the tracked host, loop `[0, 1)` at 60 BPM with a four-beat Score note at beat 0. Use a release envelope long enough to hear across the wrap and keep an independent voice sounding on the same instrument. Trace the initial `p3` of four seconds, one release of the outgoing handle before each loop-start onset, and the tail finishing under its original handle. Repeat with a wrap between block boundaries and onsets on both sides. Also verify release when there is no onset at the loop start. The independent voice continues. |
| **Exact voice release** (FR-004, FR-006, SC-002) | In an actual Csound fixture, start three overlapping finite voices with the same authored target. Tag the fixture voices independently with an authored field. Delete the middle source and observe only its release and actual terminal completion. Keep unrelated live input sounding. Reuse storage and submit the prior handle. Verify the now-active voice is unaffected. Exercise scheduled replacement and a late completion. |
| **Canonical edits** (FR-005–007, SC-003) | Commit a supported edit, undo and redo while playing. Compare project content, identity, dirty state, edit history and applied revision. Move/delete a note, shorten and then undo before its early release deadline, and change tempo while it sounds. Include the 60→240 BPM fixture with a projected earlier endpoint. Check that longer durations do not stretch an initialized voice. |
| **Track audio mute** (FR-005, FR-006, FR-011, US2/AC5) | With looping off, sustain one tone on a qualified mixer-routed Track and schedule a second pitch to start during mute. Mute from the Track header in Audio mode. After the mixer ramp, check for silent output while both activations advance. Undo the mute before either note ends. Check their handles and compare both tones after the ramp with the same frames from an unmuted run. Redo the mute and verify silence again. Repeat from the mixer strip. Switch the Track header to Event mode, mute from the header, and verify release of sounding notes and suppression of later starts. |
| **Preparation/recovery** (FR-007–008, SC-003) | Fail preparation for source A, commit valid source B while recovery is pending, and observe an unchanged audible revision until a complete successful candidate includes both. Inject exhaustion, lost reply after application, and project replacement while compile or adoption is pending. Verify authoritative status, no duplicate audible commands and no stale start. Native integration also covers failed initialization, immediate self-turnoff and retained terminal results. |
| **Compatibility and ownership** (FR-003, FR-009–010, SC-004) | With the unextended library and a deliberately partial mock, confirm ordinary Score Play falls back and reports the reason. With the qualified library, try held/tied or otherwise ineligible content and confirm the same fallback. Use [the legacy Live fixture](../../examples/pieces/stevenYi/06_theLivingOcean/the_living_ocean.blue) to exercise Sets, Trigger, Repeat and Stop. Confirm rendered and saved content retain existing contracts. Test old precompiled hosts and opcode plugins against the qualified Csound library and record the results for each enabled platform. |

Collect fixture and build identifiers, expected/observed onsets, event/activation/result traces, applied revisions and fallback reasons. Document any test that requires a manual audio or precompiled-plugin check and keep the automated portion in the lowest appropriate suite.

The recorded Phase 7 results predate the release-at-wrap and Track audio mute cases. T074 records their qualified-host results after implementation.

## Csound host evidence

### Unextended baseline

Verified on macOS 27.0.1 (26A434), ARM64, using the local Csound 7.0.0 Release build at `/Users/stevenyi/work/csound/csound/build/CsoundLib64.framework/CsoundLib64`. Its version banner names `891a1d2bbce5a3e4701d89bc4420282fea709bcc`, `csoundGetVersion()` returns 7000, and `csoundGetSizeOfMYFLT()` returns 8. The tracked discovery symbol is absent. The SHA-256 is `2ba01f5dd65c6a1bffa60e78cf8bac913b326e548730234111c8af16eec154d7`. The original checkout and build were reused read-only.

```sh
cmake --build native/blue-engine/build-darwin-arm64-debug --target test_csound_integration
LIBCSOUND_PATH=/Users/stevenyi/work/csound/csound/build/CsoundLib64.framework/CsoundLib64 \
  native/blue-engine/build-darwin-arm64-debug/tests/cpp/test_csound_integration --legacy-overlap-only
```

The inline fixture in `test_csound_integration.cpp` ran at 48 kHz, 48 frames per control block and null output. Three same-`p1=1` finite voices first rendered on the block at engine frame 48000. Each observed `p2=1.0` and `p3=0.4`. The subsequent negative-`p1` event left all three voices sounding and outside release after 20 more blocks. All three entered their natural 25 ms release tails and stopped after voice block 425. The focused run exited 0. The existing full Blue integration run with this library reached the utility case and failed because the fresh instance's utility list did not yet contain `sndinfo`.

### Tracked ABI and old binaries

The candidate source and build are in `/Users/stevenyi/work/blue3/.worktrees/runtime-score-csound` on local branch `codex/runtime-score-tracked-host`, based on the same Csound revision. Run from that source checkout. The Mac library is `build-tracked/CsoundLib64.framework/CsoundLib64`.

```sh
PATH=/opt/homebrew/opt/bison/bin:/opt/homebrew/opt/flex/bin:/opt/homebrew/bin:/usr/bin:/bin \
  cmake -S . -B build-tracked -G Ninja -DCMAKE_BUILD_TYPE=Release \
    -DBUILD_TESTS=ON -DBUILD_STATIC_LIBRARY=ON -DCMAKE_PREFIX_PATH=/opt/homebrew
cmake --build build-tracked --target tracked_event_test
ctest --test-dir build-tracked -R '^tracked_event_test$' --output-on-failure
```

All four upstream tests passed with AppleClang 21, Csound Release, 8-byte samples and calculations, 48 kHz, a 64-frame control block, synchronous single-thread initialization and null output. The first block started all three finite voices with identical authored `p1=1.125`. The unaffected same-target legacy input sounded alongside them. Releasing only the middle activation changed the mix from `0.9375` to `0.875` for exactly 15 blocks, then to `0.8125`. A deinit callback recorded the middle voice before its handle reported finished. The fixture also verified authored p-fields at nonzero engine uptime, initialization failure, immediate self-turnoff, repeated release, record exhaustion and acknowledgment, slot reuse, natural completion, foreign handle rejection and epoch invalidation on reset.

Build the probe once with the unextended headers, then run the same executable and plug-in against each binary:

```sh
original=/Users/stevenyi/work/csound/csound
baseline="$original/build/CsoundLib64.framework/CsoundLib64"
candidate="$PWD/build-tracked/CsoundLib64.framework/CsoundLib64"
probe=$(mktemp -d)
mkdir "$probe/plugins"
clang -std=c11 -dynamiclib -I "$original/include" -I "$original/build/include" \
  tests/c/fixtures/tracked_legacy_opcode.c -o "$probe/plugins/libtracked_legacy_opcode.dylib"
clang++ -std=c++17 -I "$original/include" -I "$original/build/include" \
  tests/c/fixtures/tracked_legacy_host.cpp -o "$probe/tracked_legacy_host"
"$probe/tracked_legacy_host" "$baseline" "$probe/plugins"
"$probe/tracked_legacy_host" "$candidate" "$probe/plugins"
nm -gUj "$baseline" | sort -u > "$probe/baseline-exports"
nm -gUj "$candidate" | sort -u > "$probe/candidate-exports"
comm -23 "$probe/baseline-exports" "$probe/candidate-exports"
comm -13 "$probe/baseline-exports" "$probe/candidate-exports"
```

Both probe runs passed. The existing host API rendered the old plug-in's expected samples and ran its deinit callback through the original function table. All 393 baseline exports were present, and exactly seven tracked-event symbols were added. This qualification covers the stated Mac ARM64 null-output profile. Windows, Linux, hardware-device playback, and controlled speed measurements remain unverified. Preparation excludes async-init realtime, parallel performance, beat-mode timing, sample-accurate mode and non-double numeric profiles. [Tracked host ABI](contracts/csound-tracked-host.md)

## Controlled performance validation

Follow the [performance testing guide](../../docs/performance-testing.md). Start with a controlled desktop at 48 kHz and a 64-frame control block where supported. Repeat on any additional configuration included in the enablement matrix. Use the same eligible timing fixture for correctness and measurement, extended with representative off-thread edit bursts and a worst-case due-event burst at the advertised capacity. Keep native adoption/dispatch cost, compilation-to-application time and user edit-to-audio time as separate observations.

Use dedicated engine-tagged cases with `pnpm --filter @blue/app test:performance:engine` and the existing opt-in runner. Compare under matching hardware, runtime, device and load across the runner's three fresh rounds. Record warmup and sample counts, raw reports and timing outliers. The one-quantum onset bound is an audible scheduling requirement, independent of the throughput or edit-to-audio diagnostic distributions. Missing instrumentation, setup failure, variable host conditions or skipped required cases make a speed run inconclusive. Hosted diagnostic collection does not qualify a desktop or an extension build.

## Recorded Verification Evidence (2026-12-02)

### Native Runtime Score & Compatibility Integration (T023, T031, T037)

- **Native engine binary**: `VCPKG_ROOT=/Users/stevenyi/work/blue3/native/blue-engine/.vcpkg pnpm --filter @blue/engine-native build` → `native/blue-engine/dist/darwin-arm64/blue-engine`.
- **Debug integration build**: `VCPKG_ROOT=/Users/stevenyi/work/blue3/native/blue-engine/.vcpkg cmake --build native/blue-engine/build-darwin-arm64-debug --target test_csound_integration` → exit `0`.
- **Qualified tracked Csound 7** (`LIBCSOUND_PATH=/Users/stevenyi/work/blue3/.worktrees/runtime-score-csound/build-tracked/CsoundLib64.framework/CsoundLib64`):
  - `test_csound_integration --runtime-score-only` (with `BLUE_RUNTIME_SCORE_TEST_PROFILE=1` scoped in `checkRuntimeScoreEngine()`): exit `0`:
    - `Runtime Score actual host clock: 110 loop onsets, maximum error 63.75 frames, automation matched every applied boundary`
    - `Runtime Score actual host edits: exact deletion, retrigger, ordered tails and independent same-target live input`
    - `Runtime Score engine startup, completion, retirement and fresh replay passed`
    - Covers empty-range and finite non-looping endpoint completion, late completion after predecessor release with reclaimed tracked slot reuse, and `CSOUND_TRACKED_STALE (-4)` rejection on stale handles while surviving/reused/live-input voices continue sounding.
  - `test_csound_integration --legacy-overlap-only`: exit `0` (`Legacy overlap fixture: three voices at p2=1, negative p1 did not release a finite voice, all finished at voice block 425`).
- **Unextended Csound 7 baseline** (`LIBCSOUND_PATH=/Users/stevenyi/work/csound/csound/build/CsoundLib64.framework/CsoundLib64`):
  - `test_csound_integration --runtime-score-only`: exit `77` (`Skipping Runtime Score integration: selected host lacks tracked ABI`).
  - `test_csound_integration --legacy-overlap-only`: exit `0`.
- **App compatibility & fallback matrix**:
  - Verified in `packages/blue-data/src/score/runtime-score.test.ts`, `blue-data-csd-parity.test.ts`, `blue-data-csd-scheduling.test.ts`, `packages/blue-app/src/main/engine-bridge.test.ts`, `packages/blue-app/src/main/ipc/playback-runtime-ipc.test.ts`, `packages/blue-app/src/main/global-project-history.integration.test.ts`, and `packages/blue-app/src/main/project-runtime-reconciliation.test.ts`.
  - Covers `no-protocol`, `no-extension`, `incompatible-extension` (partial mock), `unsupported-session`, `unqualified`, and `ready` hosts; rejection of held/tied notes, file-backed `AudioClip`/`AudioFile`, named/string targets, `GenericScore`, and `globalSco` without mutating project XML, `historyCopy()`, `toCSD()`, or `toDiskCSD()`; `EngineClient` T028/T026 ambiguity recovery and single bounded `not-seen` retry; and concurrent Blue Live Sets (`examples/pieces/stevenYi/06_theLivingOcean/the_living_ocean.blue`), Trigger, Repeat, and Stop isolation from Runtime Score start/publish/seek/stop/replacement.

### Workspace Functional Verification (T040)

Run in `/Users/stevenyi/work/blue3/.worktrees/clip-launcher` on `codex/clip-launcher`:

- `VCPKG_ROOT=/Users/stevenyi/work/blue3/native/blue-engine/.vcpkg pnpm --filter @blue/engine-native test` (`BypassSandbox: true` for ZMQ loopback): unit scripts `30 passed | 8 skipped (38)` (8 skipped for unbuilt Release `benchmark_engine`), CTest `18/18` passed (`100% tests passed out of 18`, `2.34s`).
- `pnpm --filter @blue/data build && pnpm --filter @blue/data docs:api && pnpm --filter @blue/data test`: ESM/CJS build `3/3`, `typedoc` (`./build/api`) passed, tests `229 passed | 3 skipped (232 files)`, `3422 passed | 23 skipped (3445 tests)`.
- `pnpm --filter @blue/engine-client build && pnpm --filter @blue/engine-client test`: build `3/3`, tests `4 passed (4 files)`, `64 passed (64 tests)`.
- `pnpm --filter @blue/app build:main && pnpm --filter @blue/app typecheck:renderer`: exit `0`.
- `pnpm --filter @blue/app test`: sandboxed `562 passed | 3 skipped (568)`; loopback-restricted `mcp-server-service.test.ts` (`13/13`) and `send-osc-script.test.ts` (`15/15`) passed with `BypassSandbox: true`, and `mixer-optimization.integration.test.ts` (`27 passed | 8 skipped (35)`) passed standalone after a parallel-worker timeout in the sandboxed batch.
- `blue-cli` (`test`, `BypassSandbox: true` for Maven `~/.m2` lock): `5 passed (5 files)`, `26 passed (26 tests)`.
- `@blue/java-runtime` (`test`, `BypassSandbox: true` for Maven `~/.m2` lock): passed (exit `0`).
- `pnpm test:scripts`: `160 passed | 1 skipped (161 tests)`.
- `pnpm lint` (`vp run lint:workspace`) & `git diff --check`: passed (`0` errors).

### Controlled Engine Performance Suite (T041)

- **Command**: `LIBCSOUND_PATH=/Users/stevenyi/work/blue3/.worktrees/runtime-score-csound/build-tracked/CsoundLib64.framework/CsoundLib64 BLUE_ENGINE_PATH=/Users/stevenyi/work/blue3/.worktrees/clip-launcher/native/blue-engine/dist/darwin-arm64/blue-engine pnpm --filter @blue/app test:performance:engine` (`BypassSandbox: true` for ZMQ IPC handshake; 3 fresh rounds, no concurrent builds or test runs).
- **Environment & build settings**: `darwin` `arm64`, `osRelease: 27.0.0`, CPU `Apple M3 Pro`, Node `v26.13.1`, Vitest `5.1.0`, revision `e808ace415472eb5eefe5b1bb4cd7fe0c9225d34` (`workingTreeDirty: true`), `blue-engine` `0.1.0` (`protocolVersion: 2`, features include `runtime-score-v1` and `mixer-metering-v1`), Csound `7.0.0` (`versionRaw: 7000`, `runtimeScoreHost: available`), 48 kHz / 64-frame control block with `-+rtaudio=null -odac -d`.
- **Verdict**: Round 1/3 `6 cases; exit 0`, Round 2/3 `6 cases; exit 0`, Round 3/3 `6 cases; exit 0`, `engine performance verdict: PASSED`.
- **Runtime Score metrics** (`packages/blue-app/performance-results/engine/measurements.json`, R1 / R2 / R3 — p50 / p95 / max ms):
  - Historical `runtime-score native adoption and 64-event due burst` (8 samples/round). Inconclusive for both native stages. These values timed publication through an IPC status poll, and the fixture did not count starts.
    - R1: `3.079 / 4.307 / 4.307` ms (`[3.228, 1.722, 1.845, 3.031, 4.275, 3.079, 4.271, 4.307]`)
    - R2: `2.916 / 3.036 / 3.036` ms (`[3.002, 3.036, 2.959, 1.688, 2.988, 2.883, 2.916, 1.668]`)
    - R3: `2.996 / 3.111 / 3.111` ms (`[3.111, 3.014, 2.996, 0.530, 3.039, 3.014, 2.482, 1.771]`)
  - `runtime-score preparation-to-application (off-thread edit burst)` (8 samples/round):
    - R1: `9.626 / 13.422 / 13.422` ms (`[11.246, 12.570, 9.606, 9.435, 9.228, 13.422, 9.626, 11.318]`)
    - R2: `8.212 / 13.336 / 13.336` ms (`[13.336, 11.302, 8.275, 10.529, 8.182, 7.765, 8.212, 7.953]`)
    - R3: `8.540 / 12.365 / 12.365` ms (`[12.365, 11.511, 9.530, 7.619, 8.540, 10.218, 7.331, 7.102]`)
  - `runtime-score edit-to-audio through meter observation` (6 samples/round):
    - R1: `30.342 / 60.439 / 60.439` ms (`[58.090, 28.305, 60.439, 30.342, 58.053, 30.211]`)
    - R2: `30.456 / 58.140 / 58.140` ms (`[57.137, 30.456, 58.140, 29.080, 30.230, 57.905]`)
    - R3: `28.864 / 60.151 / 60.151` ms (`[27.324, 60.151, 28.336, 29.035, 30.484, 28.864]`)
- **Preserved engine metrics** (R1 / R2 / R3):
  - `engine meter sustained delivery`: `34.484 / 34.390 / 34.479` Hz (arrival max `31.315 / 31.910 / 31.438` ms)
  - `playback stop request to meter reset`: `15.670 / 16.177 / 32.972` ms
  - `short score startup + playback + natural meter reset`: `531.104 / 545.495 / 537.264` ms
  - `300-gate publication through applied echo`: `2.252 / 2.309 / 2.827` ms
  - `real-engine undo through positive readback on both performances`: p95 `0.890 / 0.627 / 2.258` ms; `redo`: p95 `1.030 / 0.596 / 2.267` ms

### Release Profile Enablement & Acceptance Audit (T042, T043)

- **Enablement gate**: Both Electron main (`isRuntimeScoreProfileEnabled` in `packages/blue-app/src/main/runtime-score-publication.ts` and `packages/blue-app/src/main/main.ts`) and the native engine (`CsoundEngine::runtimeScoreReadinessLocked` in `native/blue-engine/src/engine/CsoundEngine.cpp`) enable Runtime Score by default on `darwin-arm64` (without requiring `BLUE_RUNTIME_SCORE_TEST_PROFILE=1`), support `BLUE_RUNTIME_SCORE_TEST_PROFILE=0` to force established whole-CSD playback, and leave unproven platforms/architectures (`darwin-x64`, `win32`, `linux`) on whole-CSD playback unless explicitly opted in during unpackaged/test-profile runs (`BLUE_RUNTIME_SCORE_TEST_PROFILE=1`). Runtime startup still requires both `prepareRuntimeScore` eligibility and `readiness === 'ready'`; unextended Csound libraries and non-ready configurations report their readiness category and fall back cleanly to whole-CSD playback.
- **Release-default smoke checks (with `BLUE_RUNTIME_SCORE_TEST_PROFILE` unset)**:
  - Rebuilt Release engine `native/blue-engine/dist/darwin-arm64/blue-engine` (`VCPKG_ROOT=/Users/stevenyi/work/blue3/native/blue-engine/.vcpkg pnpm --filter @blue/engine-native build`, exit `0`) and Debug `test_csound_integration` (exit `0`).
  - `LIBCSOUND_PATH=/Users/stevenyi/work/blue3/.worktrees/runtime-score-csound/build-tracked/CsoundLib64.framework/CsoundLib64 native/blue-engine/build-darwin-arm64-debug/tests/cpp/test_csound_integration --runtime-score-only`: exit `0` (verifies `BLUE_RUNTIME_SCORE_TEST_PROFILE=0` yields `RuntimeScoreReadiness::UNQUALIFIED`, then runs clock/edit/completion/retirement/replay with `BLUE_RUNTIME_SCORE_TEST_PROFILE` unset).
  - `LIBCSOUND_PATH=/Users/stevenyi/work/csound/csound/build/CsoundLib64.framework/CsoundLib64 native/blue-engine/build-darwin-arm64-debug/tests/cpp/test_csound_integration --runtime-score-only`: exit `77` (`Skipping Runtime Score integration: selected host lacks tracked ABI`).
  - `native/blue-engine/dist/darwin-arm64/blue-engine --probe-csound --json`: returns `"runtimeScoreHost":"available"` (`"ready":true`) for the tracked library and `"runtimeScoreHost":"not-present"` (`"ready":true`) for the unextended library.
  - `LIBCSOUND_PATH=/Users/stevenyi/work/blue3/.worktrees/runtime-score-csound/build-tracked/CsoundLib64.framework/CsoundLib64 BLUE_ENGINE_PATH=/Users/stevenyi/work/blue3/.worktrees/clip-launcher/native/blue-engine/dist/darwin-arm64/blue-engine pnpm --filter @blue/app exec vp test run src/main/runtime-score.performance.test.ts`: `1 passed | 1 skipped (2)` in `1413ms` (exit `0`) exercising the macOS ARM64 release default.
- **FR-001–010 & SC-001–004 audit**: All functional requirements and measurable outcomes match [the specification](spec.md) and [implementation plan](plan.md) with no unrecorded divergences (`spec.md` and `plan.md` unchanged).

### Phase 7 Convergence Verification (T044–T058)

- **Resolved convergence items (`T044`–`T058`)**:
  - `T044`: Added `startupDependencySignature` to `buildRuntimeScoreCSD` / `RuntimeScorePreparation` (excluding project metadata comments and mutable beat-0 parameter/panner `init` values) and updated `startRuntimeScorePublication` in `main.ts` to compare `startupDependencySignature`.
  - `T045`: Enforced active automation channel validation in `runtime-score.ts` (`<=256` channels, `<=65536` points, 1–63 byte NUL-free UTF-8 names, `<=256`-byte canonical ASCII resolution, finite values, nonnegative strictly increasing beat times).
  - `T046`: Coordinated `runtimeScoreOwned: true` on `'timeline'` in `ProjectRuntimeReconciliation` and `main.ts` so Runtime-Score-handled edits (Score, track/layer/mixer mute/solo audibility, automation, transport/tempo/loop/render-window) route to `onRuntimeScoreCommit` without false `restart-required` outcomes or duplicate ops while preserving live scalar writes and `'blueLive'` independence.
  - `T047`: Broadcast terminal `transport: 'stopped'` before clearing `runtimeScoreSession` on unexpected exit, `killEngine()`, and failed `stopEngine()` in `EngineBridge`, retired `runtimeScoreStatus` on terminal `setStatus` transitions, and fell back to `stopPlayback()` in `playback-store.ts`.
  - `T048`: Gated tracked-host engine performance cases in `scripts/run-performance-tests.mjs`, `vitest.performance.engine.config.mts`, `runtime-score.performance.test.ts`, `.github/workflows/performance.yml`, and `docs/performance-testing.md` so unextended Csound 7.0.0 runs pass with 5 core cases while `BLUE_REQUIRE_TRACKED_PERFORMANCE_ENGINE=1` fails setup strictly.
  - `T049`: Fixed `RuntimeScoreTransport::position()` boundary rollover when `loopStart_ + remainder >= loopEnd_` and pending wrap handling in `RuntimeScoreTransport::setLoop()`.
  - `T050`: Restricted `EngineClient` ambiguous-publish recovery to strict `status.appliedRevision === mutation.identity`.
  - `T051`: Routed explicit `seek` through `RUNTIME_SCORE_CONTROL_CHANNEL` without requiring a Score revision change, tracked `startBeat` across explicit seeks, and decoupled follow-up `set-loop`/`seek` rejections from applied Score revisions via `controlFailure`.
  - `T052`: Propagated semantic edit labels through `ProjectHistory` → `ProjectRuntimeReconciliation` → `RuntimeScorePublisher` → `main.ts` pending/failed diagnostics with stop/play guidance, and refined `RuntimeScoreStatus` in `PlaybackControls.tsx` (zero typography lint overrides).
  - `T053`: Distinguished explicit `STOPPED` (`USER_STOP` / explicit stop request) from natural `COMPLETED` across native `RuntimeScoreSession`/`CsoundEngine`, `EngineBridge`, and `ToolbarDisplays.tsx`.
  - `T054`: Guarded `runtimeFallback()`, `abortIfFenced()`, post-await error paths, and `catch` in `EngineBridge.playCSD()` with `runtime.isCurrent()` and `fence?.check()`.
  - `T055`: Cleared `pendingReady_` before publishing `resultWrite_` in `RuntimeScorePublication.h` and synchronously acknowledged/evicted zero-tail `kFinished` voices in `RuntimeScoreReconciliation.cpp`.
  - `T056`: Cleaned up `runtimeScore_` on `prepareHost()` failure, returned `DEPENDENCY` on initial predecessor mismatch and validated `ksmps > 0` in `CsoundEngine.cpp`, preserved boundary-rejected revision status on retry, and qualified `PianoRoll` note templates even for empty rolls.
  - `T057`: Promoted `runtime-score-local-check.browser.test.tsx` to permanent Chromium test `packages/blue-app/src/renderer/browser/runtime-score-controls.browser.test.tsx` with store/watermark reset cleanup.
  - `T058`: Hardened `sampleRate`/`ksmps` positive integer validation, unresolved `instr == null`, open-ended `renderStartTime === 0 && renderEndTime === 0`, native `maxRecords <= 4096`, unknown trigger states, authored `p2` comparison, automated `SET_CHANNEL` rejection, and pre-poll `reportRuntimeScorePreparation` emission when `runtime.status === null`.
- **Post-convergence workspace checks**:
  - `VCPKG_ROOT=/Users/stevenyi/work/blue3/native/blue-engine/.vcpkg pnpm --filter @blue/engine-native test`: **18/18 CTest passed** (`1.59s`); unit scripts `30 passed | 8 skipped` (Release `benchmark_engine` absent).
  - Release-default `env -u BLUE_RUNTIME_SCORE_TEST_PROFILE test_csound_integration --runtime-score-only`: tracked `CsoundLib64` **exit 0** (`110 loop onsets, maximum error 63.75 frames`, edits, startup/completion/retirement/replay); unextended `CsoundLib64` **exit 77** (`Skipping Runtime Score integration: selected host lacks tracked ABI`).
  - `pnpm --filter @blue/data build && pnpm --filter @blue/data docs:api && pnpm --filter @blue/data test`: **exit 0** (`229 passed | 3 skipped` files; `3426 passed | 23 skipped` tests).
  - `pnpm --filter @blue/engine-client build && pnpm --filter @blue/engine-client test`: **exit 0** (`4/4` files, `67/67` tests).
  - `pnpm --filter @blue/app build:main && pnpm --filter @blue/app typecheck:renderer`: **exit 0**.
  - `pnpm --filter @blue/app test` + `BypassSandbox: true` loopback files (`mcp-server-service.test.ts` `13/13`, `send-osc-script.test.ts` `15/15`): **565 passed | 3 skipped | 0 failed**; Chromium browser test `src/renderer/browser/runtime-score-controls.browser.test.tsx`: **1/1 passed**.
  - `pnpm test:scripts`: **160 passed | 1 skipped | 0 failed**.
  - `pnpm lint` (`6/6` workspace tasks, `0` errors, `0` formatting issues, `0` typography findings) and `git diff --check`: **exit 0**.
- **T048 engine performance matrix**:
  - Unextended `CsoundLib64` (`BLUE_PERFORMANCE_ROUNDS=1`): **PASSED** with **5 cases** (`exit 0`, `runtimeScoreTrackedSuite: "excluded-unextended-host"`).
  - Unextended `CsoundLib64` + `BLUE_REQUIRE_TRACKED_PERFORMANCE_ENGINE=1`: **FAILED setup strictly** (`exit 1`: `requires a tracked Csound 7 library (csound.runtimeScoreHost=available, got not-present)`).
  - Tracked `CsoundLib64` (3 fresh rounds, `darwin-arm64`, Apple M3 Pro, Node `v26.13.1`, Vitest `5.1.0`, `runtimeScoreTrackedSuite: "included"`, `packages/blue-app/performance-results/engine/measurements.json`): **PASSED** all 3 rounds with **6 cases** (`verdict.status: "passed"`):
    - Historical `runtime-score native adoption and 64-event due burst` (IPC publication through observation, actual starts uncounted, native stages inconclusive). Results in p50 / p95 / max ms: R1 `2.913 / 4.206 / 4.206`, R2 `2.894 / 4.190 / 4.190`, R3 `2.867 / 4.202 / 4.202`
    - `runtime-score preparation-to-application (off-thread edit burst)` (p50 / p95 / max ms): R1 `7.553 / 10.234 / 10.234`, R2 `7.931 / 9.336 / 9.336`, R3 `8.172 / 9.419 / 9.419`
    - `runtime-score edit-to-audio through meter observation` (p50 / p95 / max ms): R1 `29.935 / 60.482 / 60.482`, R2 `29.130 / 30.832 / 30.832`, R3 `29.665 / 56.808 / 56.808`
    - Core metrics (R1 / R2 / R3): `engine meter sustained delivery` `34.335 / 34.372 / 34.423` Hz (max interval `31.951 / 31.564 / 31.175` ms); `playback stop request to meter reset` `19.994 / 20.054 / 21.838` ms; `short score startup + playback + natural meter reset` `534.936 / 523.289 / 533.672` ms; `300-gate publication through applied echo` `1.743 / 2.019 / 1.615` ms; `real-engine undo` p95 `0.383 / 0.378 / 0.329` ms; `real-engine redo` p95 `0.388 / 0.453 / 0.341` ms.

### Playback qualification and regression results (T060–T073)

Default Runtime Score playback requires macOS ARM64, tracked double-precision Csound 7.0.0, 48 kHz, 64-frame blocks and the null realtime backend with DAC output. Electron checks the platform and requested settings before Score preparation. The sidecar checks the selected library and compiled configuration before publication. Hardware output and the tested 44.1 kHz / 32-frame configuration select whole-CSD playback with a reason. This narrows the historical T043 release profile above.

- The actual tracked host rejected stale orchestra owners after recompilation and after a failed host preparation. A new owner could publish after valid preparation.
- Debug native tests cover rejection of an 80-voice field edit, retained release tails at capacity, combined incoming/outgoing bursts, and atomic loop/end changes with undo and redo. Fixed automation values and mixed gate targets apply on the accepted revision boundary. A rejected revision retains the previous notes and channel values.
- Main-process and renderer tests cover cancelled and rejected render-start previews, ordered Play and seek results, Stop during preparation, project replacement during fallback, and edit diagnostics across connection recovery. The Chromium test exercises the toolbar at desktop size.
- Gate-only mute, undo and redo preserve the Track and channel identities and dirty state. They publish while a Score edit is pending or failed. A mixed edit reserves the inactive bank and commits its targets and token with the Score candidate. See the actual-host observations below.
- The full debug Csound integration matrix also exercised utilities and metering on both libraries. The existing utility test failed because a fresh instance did not expose `sndinfo`. The 44.1 kHz / 32-frame debug metering soak exceeded its 72.56 µs overhead limit on both hosts. Channel bridge, lifecycle stress and meter sampling passed on both. The controlled Release measurements below use the qualified Runtime Score configuration.

Final workspace verification passed with `pnpm test`, `pnpm lint`, the Electron main build, renderer typecheck, strict data API documentation build and `git diff --check`. The workspace run passed 6,900 app tests, 3,445 data tests, 67 engine-client tests, 26 CLI tests, 18 native unit CTests and 160 tooling tests. The staged Release sidecar matches the measured binary and reports the tracked host as available and the unextended host as not present.

### Corrected native block measurements (T059)

All six engine cases passed in each of three fresh rounds on the Apple M3 Pro (Darwin arm64 27.0.0, Node v26.13.1, Vitest 5.1.0). The Release sidecar advertised `runtime-score-v2` and dynamically loaded the qualified tracked double-precision Csound 7.0.0 on the 48 kHz, 64-frame null backend. Builds and other test runs were held for the measurement.

From the worktree root, run the following with the tracked library selected as in T041.

```sh
BLUE_ENGINE_PATH="$PWD/native/blue-engine/build-darwin-arm64-release/blue-engine" \
  BLUE_REQUIRE_TRACKED_PERFORMANCE_ENGINE=1 pnpm --filter @blue/app test:performance:engine
```

Each burst began 100 ms after the sampled project position. All ten bursts per round, including two warmups, initialized exactly 64 Csound instances and reported zero dispatch failures. The ordinary real-engine correctness test asserts the same count with profiling disabled. The audio thread timed revision adoption and due dispatch in their respective blocks. The IPC observation includes publication and status polling. The table gives p50 / p95 (maximum) in milliseconds.

| Measurement | Round 1 | Round 2 | Round 3 |
| --- | ---: | ---: | ---: |
| native revision adoption | 0.004667 / 0.099125 | 0.010250 / 0.096584 | 0.005125 / 0.067583 |
| native 64-start dispatch | 0.283541 / 5.324875 | 0.231458 / 0.272500 | 0.364084 / 2.138125 |
| IPC publication to applied observation | 2.973792 / 3.588167 | 3.039708 / 5.229292 | 2.671542 / 5.266667 |
| preparation-to-application (off-thread edit burst) | 7.776708 / 9.164250 | 7.888750 / 9.975375 | 7.988416 / 8.989500 |
| edit-to-audio through meter observation | 30.591291 / 60.863834 | 29.623416 / 58.024208 | 27.679542 / 55.492875 |

Two native dispatch samples exceeded the 1.333 ms block period: 5.324875 ms in round 1 and 2.138125 ms in round 3. The null backend initialized every voice. These wall-clock outliers leave hardware-device deadline behavior unqualified.

Raw native samples in milliseconds, excluding the two warmups. The archived v2 report, including IPC samples, is in `packages/blue-app/performance-results/runtime-score-v2-engine/measurements.json`.

| Round | Revision adoption | 64-start dispatch |
| --- | --- | --- |
| 1 | 0.003125, 0.005791, 0.004500, 0.006166, 0.004500, 0.006958, 0.004667, 0.099125 | 0.276250, 0.959125, 5.324875, 0.237791, 0.466625, 0.220292, 0.347125, 0.283541 |
| 2 | 0.048958, 0.005375, 0.010250, 0.096584, 0.077375, 0.007791, 0.007958, 0.070500 | 0.252334, 0.272500, 0.233250, 0.231458, 0.206625, 0.200333, 0.187250, 0.233000 |
| 3 | 0.006292, 0.005333, 0.003958, 0.014875, 0.002792, 0.003291, 0.005125, 0.067583 | 0.460666, 0.478041, 0.226541, 0.487375, 2.138125, 0.364084, 0.119250, 0.124833 |

### Tracked-host playback and gate history (T065, T074)

The macOS arm64 fixture loaded the dynamically linked double-precision Csound 7.0.0 library at `../runtime-score-csound/build-tracked/CsoundLib64.framework/CsoundLib64`, SHA-256 `9fd18fae9f9ffb3704e59099b064c2bcf83fcb64afb29f583d6e6ee7f0909253`. With `LIBCSOUND_PATH` set to that library and `BLUE_ENGINE_PATH` set to the Release worktree sidecar, both checks passed.

- `native/blue-engine/build-darwin-arm64-release/tests/cpp/test_csound_integration --runtime-score-only` exercised the tracked host at 48 kHz / 64 frames. A 2,032-frame loop included a second onset one frame before wrap. The real dispatch observer saw the old head sounding when the outgoing onset fired and both old handles releasing before the incoming onset on every wrap. Across five passes there were five loop-start and four outgoing onsets. Their 20 ms tails contributed exactly 60 blocks. An independent live voice on the same instrument contributed 0.5 to every measured block.
- The native gate fixture compared a muted run and an unmuted reference one block at a time. Gain fell to zero before the second note activated at block 12. Both saved handles stayed sounding throughout all 40 blocks. After the five-millisecond unmute ramp the rendered samples matched the sum of the reference voices at their current envelope positions. Redo silenced both after the gate ramp.
- `pnpm --filter @blue/app exec vp test run src/main/runtime-score.performance.test.ts` passed both ordinary cases. A generated Track mixer ran under the null backend. Committing the Audio-mode header mute, undoing and redoing it through project history produced applied gate tokens 1, 2 and 3. Post-mixer block power was exactly zero during mute, including the second native start. Separate block-frequency projections on the 750 Hz and 1,500 Hz oscillators measured both pitches after undo at their expected relative amplitudes (1:2). Both ages advanced and the init count stayed at two. Redo restored silence. The applied Score revision stayed at 1 throughout.
- The ordinary real-client case also admitted and then rejected a one-frame loop at a nonzero frame. Both the exact command lookup and retry returned the original rejected result with effective frame zero. Replaying a boundary-rejected revision through the TypeScript decoder preserved the playing predecessor.

### Atomic edits and recovery (T075–T081)

Runtime Score v3 carries the optional render-start reanchor with the revised notes. The tracked Csound test exercised a revision containing a missing envelope channel and a valid fixed value changing from 1 to 9. Startup identified the missing channel and permitted whole-CSD fallback. During playback the engine retained revision 1, fixed value 1 and the original note signal of 0.25. Correcting the envelope target applied its value of 2, the fixed value of 9 and the new note signal of 0.5 together. Both Debug and Release passed the 18 host-independent native tests and the tracked Csound integration test.

The real engine-client test queried the applied revision, retrieved a retained boundary rejection, and asked the sidecar to abandon an unseen revision. Sending the original publication afterward returned a dependency failure. A second lookup confirmed the same unseen result and the predecessor kept playing. The mixer tests also exercise a missing echo, a lost mixed publication reply, and recovery before a subsequent gate-only edit.

ProjectHistory tests rejected a note-and-mute edit on Track A, muted Track B, undid and redid B, then repaired A. A stayed audible until its note and mute applied together. Undoing the original mixed edit restored its note and gate, including when history used a structural snapshot. A mixed note and level edit held the fader until adoption. A later adjustment to the same fader ran after it. Undo after a lost reply restored the prior level, and independent previews survived unrelated Score revisions.

The reanchor tests moved a note and the non-looping render start to beat 4 in one commit. A rejected revision kept the cursor and schedule at the predecessor. Correction, undo and redo each fired the destination onset once. A newer render-start gesture superseded an older edit still waiting for its mixer bank.

The Chromium transport fixture exercised Play, the Space shortcut and explicit Stop during a finite Score's release tail. Play and Space each started one fresh session. The old completion left the new session playing. The Play and Stop controls both fit in the desktop toolbar during the drain.

The final workspace run passed 6,913 app tests, 3,445 data tests, 74 engine-client tests, 26 CLI tests, 18 native CTests and 160 tooling tests. The Electron main build, renderer typecheck, four Chromium transport cases, workspace lint and whitespace checks passed. The staged Release sidecar matched the build output byte-for-byte and probed `runtime-score-v3` with both Csound libraries. The tracked host reported available and the unextended host reported not present.

The staged v3 sidecar passed all six engine performance cases in each of three fresh rounds on the Apple M3 Pro with tracked Csound 7.0.0, 48 kHz, 64-frame blocks and null audio. The run began after builds and correctness suites finished. Each measured burst started all 64 voices. All 24 native dispatch samples fell within the 1.333 ms block period, with a maximum of 0.413 ms. Hardware output remains unqualified. The round reports and raw samples are in `packages/blue-app/performance-results/runtime-score-v3-engine/`.

| Measurement (p95 in ms) | Round 1 | Round 2 | Round 3 |
| --- | ---: | ---: | ---: |
| Native revision adoption | 0.098 | 0.105 | 0.114 |
| Native 64-start dispatch | 0.413 | 0.249 | 0.317 |
| IPC publication to applied observation | 9.578 | 4.304 | 2.973 |
| Preparation to application | 10.697 | 10.871 | 17.395 |
| Edit to observed audio | 56.663 | 58.651 | 58.165 |

### Live edit recovery and block timing (T082–T088)

The history and mixer tests exercised a ruler gesture at beat 4, a rejected rollback to beat 0, and a covering edit after communication recovered. A lost reply was resolved under its original command ID. A newer gesture or session kept ownership of its cursor. With looping enabled, recovery confirmed a separate seek before publishing the loop. The gate tests rejected Track A’s bank write, then confirmed mute, undo and redo on Track B. The audible vector retained A’s outstanding change. A mixed note-and-mute change applied with its Score revision.

The app bridge tests held a live pan write or predecessor lookup while a note was added and then deleted. Only the revision containing the deletion reached the engine. When the first edit was already on the wire, it settled under its own revision and the deletion used its applied revision as predecessor. The client repeated the pre-send test with a status request ahead of the publication on the socket.

On tracked Csound 7.0.0 at 48 kHz with 64-frame blocks, an unrelated future note added at frame 280064 (96 BPM) or 40064 (75 BPM) left each original onset sounding exactly once. A note at logical frames 1–192 entered release at frame 256 in both the edited and control recordings. Shortening a longer note brought its release to frame 256, speeding up its tempo moved release to frame 320, and undo before release restored frame 512.

The native boundary tests held 4,095 of 4,096 voice records and issued a revision-dependent Seek to a two-note chord. The revision applied, the command retained its capacity rejection, and the cursor and existing voices continued. After one completion, a fresh Seek started both notes. Tests for a paused target and opening chord also confirmed that the transport waits for the whole chord to fit.

The v4 sidecar returned the missing automation channel name and the 64-start limit for two rejected live revisions. An exact-revision lookup returned the same cause. The renderer-facing status identified the failed edit, supplied a recovery action and continued to report the audible predecessor after a lost reply.

The staged Release sidecar matched the build output byte for byte. It reported `runtime-score-v4` and identified the tracked host as available and the unextended Csound 7.0.0 host as lacking the extension. Both ordinary real-sidecar tests, all four Chromium transport cases, and all 19 host-independent and tracked Runtime Score Release CTests passed. The full tracked Debug matrix passed 22 of 24. Its two previously recorded failures reproduced on this host. The fresh Csound instance could not run `sndinfo`, and the separate 44.1 kHz / 32-frame metering soak measured 83.95 µs overhead against its 72.56 µs limit.

The final workspace suite passed 6,929 app tests, 3,445 data tests, 76 engine-client tests, 26 CLI tests, 38 native script tests, 18 host-independent CTests and 160 workspace tooling tests. The Electron main build, renderer typecheck, workspace lint and whitespace check also passed.

All six opt-in engine cases passed in each of three rounds after the correctness suites and builds finished. On the Apple M3 Pro with tracked Csound 7.0.0, null output, 48 kHz and 64 frames per block, all 24 measured bursts started 64 voices. The maximum native dispatch time was 0.164 ms within a 1.333 ms block period. The separate IPC observation reached 27.050 ms in round three. Hardware output remains unqualified. The v4 measurements and raw samples are in `packages/blue-app/performance-results/runtime-score-v4-engine/measurements.json`.

| Measurement (p95 in ms) | Round 1 | Round 2 | Round 3 |
| --- | ---: | ---: | ---: |
| Native revision adoption | 0.034 | 0.046 | 0.005 |
| Native 64-start dispatch | 0.127 | 0.104 | 0.164 |
| IPC publication to applied observation | 3.261 | 5.370 | 27.050 |
| Preparation to application | 19.790 | 37.547 | 69.040 |
| Edit to observed audio | 59.067 | 77.341 | 60.172 |

### Delayed seeks, mixer writes and edited loop boundaries (T089–T092)

With Runtime Score v5, a ruler seek to beat 4 was held while history cancelled the gesture to beat 0. The sidecar reported the original ID unseen and fenced it. A covering note edit applied, then late delivery of the seek returned a rejection. The transport continued from the restored start, and the beat-4 note waited until its authored onset. Repeating the fenced lookup returned the same result. An observational lookup preserved same-ID retry for a current gesture.

On the real two-bank Track mixer, the first mute selected token 1 and its acknowledgment was dropped. A later request to mute Track B staged its vector in the inactive bank. The sidecar rejected the switch atomically when given an invalid channel alongside the commit. The active vector still muted only Track A. Undo and redo selected tokens 2 and 3, and both original voices kept advancing their envelopes. The client and native tests also exercise a write that never arrived, fencing it by its original identity before the bank is reused.

Tracked Csound at 48 kHz and 64 frames per block rendered each onset exactly once at beat 28/3 (96 BPM) and beat 25/24 (75 BPM). Adding a step to 120 BPM at beat 20, at engine frames 280064 and 40064 respectively, matched the unedited controls. Changing the timing at the playhead to 76 or 124 BPM kept the current beat and the previously consumed edge. Two neighbouring authored beats that rounded to a single new frame stayed on their respective sides of that edge, including on resume from a paused seek.

At engine frame 128, a loop over project frames [0, 96) had reached project frame 32 on its next pass. Both a revision extending the end to 192 and a Set Loop command reapplying the old range played frame 80 on the outgoing pass, excluded frame 96, released both outgoing voices and then played frame 0 on the incoming pass. The real Csound mixer rendered 0.40625 from the two release tails and the new head. A transition requiring 65 starts was rejected before replacing the audible loop.

The staged Release engine matched the build output byte for byte and advertised `runtime-score-v5` and `batch-gate-writes-v1`. The probe found the tracked extension in the qualified Csound 7.0.0 library and reported it absent in the unextended library. All 20 Release checks covering host-independent behavior, tracked Runtime Score and the channel bridge passed. The final real-sidecar run passed 13 ordinary tests across the Runtime Score and history integration suites. All four Chromium transport cases passed.

Workspace tests, workspace lint, the Electron main build, renderer typecheck and whitespace checks passed. The workspace run included 6,937 app, 3,445 data, 26 CLI and 160 tooling tests. The final engine-client suite passed 83 tests. The full tracked Debug matrix passed 22 of 24. The previously recorded `sndinfo` failure reproduced, and the separate 44.1 kHz / 32-frame metering soak measured 88.02 µs overhead against a 72.56 µs limit.

On the Apple M3 Pro with tracked Csound, 48 kHz, 64-frame blocks and null audio, the final staged release passed all six engine performance cases in each of three rounds. All 24 bursts started 64 voices. Maximum native dispatch time was 0.088 ms within the 1.333 ms block period. The 300-gate case used the negotiated ordered-write path and verified the entire active bank. All three switches completed within its 100 ms budget. Hardware output remains unqualified. Raw samples are in `packages/blue-app/performance-results/phase-12-v5-engine/measurements.json`.

| Measurement (p95 in ms) | Round 1 | Round 2 | Round 3 |
| --- | ---: | ---: | ---: |
| 300-gate publication through applied echo | 8.114 | 15.200 | 8.150 |
| Native revision adoption | 0.027 | 0.029 | 0.027 |
| Native 64-start dispatch | 0.088 | 0.079 | 0.066 |
| IPC publication to applied observation | 4.345 | 4.328 | 3.011 |
| Preparation to application | 11.586 | 11.365 | 10.592 |
| Edit to observed audio | 61.743 | 58.954 | 61.736 |

### Global tempo, mixer ordering and authored range edges (T093–T096)

A live mixer gain of 0.25 was queued behind other channel writes. A subsequent revision changed note amplitude to 0.5 and gain to 0.75. The rendered product was 0.375 from adoption onward, including after the older batch drained. Undo produced 0.0625 and redo restored 0.375. While a gain acknowledgment was outstanding, an independent control remained responsive. An unresolved write to the same channel blocked publication with a recovery diagnostic. Replacing the performance cleared the old reservation, and its late reply left the new gain intact.

The whole-CSD audio tests measured first onsets at 1.0 s for a global 120 BPM statement with an enabled 60 BPM map, 1.75 s for a global 60→120 ramp played from beat 2, and 2.0 s for an out-of-order global statement. Runtime Score now reports an eligibility reason for each. An ordered ramp played from zero, matching global and project ramps, and a constant global tempo played from beat 2 all agreed with whole-CSD audio within one 64-frame block at 48 kHz.

Shortening a 256-frame loop to 112 at engine frame 128 started the outgoing frame-80 note, released both outgoing voices, and started the incoming frame-0 note. A revision and a Set Loop command each matched the 25-block rendered control with the shorter range from startup. The mixer measured 0.40625 in the wrap block. With room for just one of the two starts, the engine rejected the transition before releasing either voice.

At 76 BPM the note at beat 28/3 and its next representable neighbour project to the same frame. On tracked Csound, Play, Seek and a loop starting at the later beat each initialized only the later note. A loop or finite range ending there initialized only the earlier one. Each test checked the instrument initialization count and its amplitude to distinguish the two notes. Pausing and seeking in either order preserved an authored target just inside a new loop end. An exact endpoint seek wrapped to the loop start. Both Set Loop and a range revision exercised these cases.

The staged Release binary matched the built artifact and advertised `runtime-score-v5` and `runtime-score-channel-order-v1`. Probes identified the tracked Csound 7.0.0 extension and correctly reported its absence in the unextended library. All 20 targeted Release native checks, 19 real-sidecar history and playback tests, and four Chromium transport cases passed. Workspace tests passed with 6,941 app, 3,446 data, 86 engine-client, 26 CLI, and 160 tooling tests. Workspace lint, the main build, renderer typecheck and whitespace checks passed.

The full tracked Debug matrix passed 22 of 24. The previously recorded standalone `sndinfo` utility failure reproduced. The 44.1 kHz / 32-frame metering benchmark measured 79.85 µs of overhead against its 72.56 µs limit. Every Runtime Score case in that matrix passed.

All six performance cases passed in each of three rounds on the Apple M3 Pro using the staged Release engine, tracked Csound, 48 kHz, 64-frame blocks and null audio. All 24 measured bursts dispatched 64 notes. The slowest dispatch took 0.514 ms of the 1.333 ms block period, up from 0.088 ms in the recorded Phase 12 run. Qualification covers this null-audio configuration. Raw samples are in `packages/blue-app/performance-results/engine/measurements.json`.

| Measurement (p95 in ms) | Round 1 | Round 2 | Round 3 |
| --- | ---: | ---: | ---: |
| 300-gate publication through applied echo | 8.300 | 21.222 | 8.264 |
| Native revision adoption | 0.007 | 0.084 | 0.090 |
| Native 64-start dispatch | 0.483 | 0.514 | 0.461 |
| IPC publication to applied observation | 5.283 | 4.740 | 4.784 |
| Preparation to application | 13.111 | 11.774 | 11.279 |
| Edit to observed audio | 59.985 | 60.077 | 58.671 |

### Selected ranges inside project tempo ramps (T097)

A PianoRoll used a project tempo ramp from 60 BPM at beat 0 to 120 BPM at beat 4, with an empty global Score. The staged sidecar recorded both paths at 48 kHz with 64-frame blocks. All frame numbers below identify the first audible sample.

| Selected beat range | Note beat | Whole-CSD frame | Runtime frame before fix | Previous delay |
| --- | ---: | ---: | ---: | ---: |
| [2, 4.5) | 4 | 56,001 | 60,033 | 4,032 frames |
| [0, 2) | 1 | 44,033 | 45,057 | 1,024 frames |
| [1, 3) | 2 | 35,649 | 39,041 | 3,392 frames |

All three ranges now select whole-CSD playback with a reason identifying the tempo ramp. A live history edit moving the end from beat 4.5 to beat 2 reported that reason while the previous revision continued playing. Undo restored the eligible range and published the new revision.

With the corrected preparation, both paths produced the same first audible frame for each control. The full [0, 4) ramp started the beat-2 note at frame 84,033. The constant 90 BPM [1, 3) range started the beat-2 note at frame 32,001. A serialized zero-start, zero-end range with the project ramp used its initial 60 BPM and started the beat-2 note at frame 96,001. All 12 global and project tempo comparisons passed on tracked Csound.

### Stock Csound voice-control probe

On 2026-12-03 a standalone C host linked to the installed, unextended Csound 7.0.0 library at revision `891a1d2bbce5a3e4701d89bc4420282fea709bcc` and verified that the tracked discovery symbol was absent. It rendered stereo at 48 kHz with 64-frame blocks and device output disabled. The host submitted three controller events through `csoundEventString()`. Each controller obtained a separate `Instr` reference for the target it scheduled. A fourth note went directly to the target as an independent input.

```csound
voice:Instr = schedule(p5, 0, p6, p4, p7)
ktarget chnget "release-slot"
kstop = (ktarget == p4 ? 1 : 0)
turnoff(voice, kstop)
```

In this fixture `p4` identified the controller slot, `p5` selected the target instrument, `p6` set its duration, and `p7` set its test amplitude. All four target voices observed `p1 = 1.125` and `p3 = 0.4`. The host selected slot 2 with `csoundSetControlChannel()`. Output was 0.46875 before release, 0.40625 during its 25 ms release tail, and 0.34375 afterward. Only voice 2 entered release. The other three continued rendering.

This establishes a stock-library route for the overlapping-note case. Production qualification still needs to cover initialization failure and self-turnoff, stale references after voice reuse or session replacement, command ordering at a block boundary, and sustained workload at the declared limits. [Csound schedule](https://csound.com/manual/opcodes/schedule/) · [Csound turnoff](https://csound.com/manual/opcodes/turnoff/)
