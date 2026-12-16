# Validate dynamic mixer routing

## Implementation closeout

The required routing and packaged checks passed on macOS, Windows and Linux
at `f0eba168a`. See [cross-platform routing evidence](#cross-platform-routing-evidence).
On 2026-12-14, the macOS arm64 Release sidecar rebuilt from `add04245b`
passed 42 native Release tests with double-precision Csound 7.1.0 at
`d0a1283ef`. The 146 app cases included dynamic routing, independent
disk comparisons and same-block Orchestra edits with dummy audio.
Hosted correctness passed at the same Blue revision. [Audio correctness workflow](https://github.com/kunstmusik/blue/actions/runs/49209908991)

The [stable 3.0.0 checklist](../../docs/desktop-audio-qualification.md) tracks the
candidate rerun, native keyboard, IME and accessibility checks, and the
physical routing matrix with CPU and callback evidence.

## CI baseline

At `ced137f0e` the [stock CI setup](../../.github/actions/setup-stock-csound/action.yml) pins double Csound 7.0.0. The [audio suite](https://github.com/kunstmusik/blue/actions/runs/49105851530) and [packaged checks](https://github.com/kunstmusik/blue/actions/runs/49105851568) passed on Linux, Windows and macOS. The former 7010-only qualification failure has been resolved. These runs establish the pre-routing baseline only.

## Cross-platform routing evidence

At `f0eba168a`, T068, T076, T084 and T087 passed on a single revision.
The [audio workflow](../../.github/workflows/audio-clip-correctness.yml) checked the stock
CLI against the loaded double-precision library and required a ready sidecar
with routing. Each platform passed all 34 routing cases and both packaged
Mixer and Orchestra checks. The package runs exercised the main and detached
Mixer with Render on Play and Always On.

| Target | Loaded Csound | Required routing and audio | Packaging |
| --- | --- | --- | --- |
| macOS arm64 | 7.0.0, CsoundLib64.framework | [audio](https://github.com/kunstmusik/blue/actions/runs/49193956481/job/151335407343) | [package](https://github.com/kunstmusik/blue/actions/runs/49193956447/job/151335407027) |
| Linux x64 | 7.0.0, libcsound64.so | [audio](https://github.com/kunstmusik/blue/actions/runs/49193956481/job/151335407887) | [package](https://github.com/kunstmusik/blue/actions/runs/49193956447/job/151335407339) |
| Windows x64 | 7.0.0, csound7_64.dll | [audio](https://github.com/kunstmusik/blue/actions/runs/49193956481/job/151335407677) | [package](https://github.com/kunstmusik/blue/actions/runs/49193956447/job/151335407241) |

The [bridge](../../packages/blue-app/src/main/engine-bridge.ts) requires a ready
routing snapshot at the installed generation and audible revision. The
[controls test](../../packages/blue-app/src/main/live-routing-controls.integration.test.ts)
also required the optional route automation capability and verified restoration
of an automated Send at the current beat. On all three hosts a fixed mixer
peer deferred incompatible edits while looping and Apply continued. Linux
also ran a pre-negotiation sidecar and verified ordinary Score fallback.

This evidence belongs to the revision above. Rerun the matrix for a changed
candidate. Native shortcuts, IME, screen readers, physical timing and the
silent buffer at frame 77,056 still need the separate desktop and device runs.

## Setup

From the clip-launcher worktree use the [desktop prerequisites](../../README.md) and [native guide](../../native/blue-engine/README.md#building). Install matching stock double Csound, headers, plugins and command-line renderer. Use a clean profile, disposable projects and low monitor volume. Confirm the current runtime version, advertised routing and instance readiness. Use the installed Csound 7 capabilities for Apply. Include the stock CI runtime and a local 7.1 build when available. Exercise fallback with a peer lacking the feature. Use 44.1 and 48 kHz stereo at ksmps 64 for reference measurements and include alternate supported layouts for correctness.

```sh
pnpm install --frozen-lockfile
pnpm build
pnpm --filter @blue/app engine:prepare
pnpm verify:native-workspace
csound --version
pnpm --filter @blue/engine-native test
pnpm --filter @blue/engine-native test:integration
```

Select the actual staged binary. In a POSIX shell use `export BLUE_ENGINE_PATH="$PWD/packages/blue-app/.engine-stage/blue-engine"`. On Windows use PowerShell `$env:BLUE_ENGINE_PATH = (Resolve-Path 'packages/blue-app/.engine-stage/blue-engine.exe').Path`. Confirm the file exists. Use equivalent native environment variables for the commands below.

## Check fixed-routing fallback

Run the [existing pending-route tests](../../packages/blue-app/src/main/live-orchestra-workflow.integration.test.ts) with the routing capability absent. With mixer enabled and two Orchestra sources playing, add a subchannel. Check that routing is shown as pending and that Apply and looping continue. Capture current static renders, unchanged project XML, old-peer behavior and pre-existing failures.

## Four independent listening checks

1. **Room** Start a dry loop with no returns. Add Room, insert wet ReverbSC, choose Room directly for two Post Sends. Cancel a third Add and check history. Raise one amount from zero and then the other. Listen for the wet return without transient dry doubling. Apply a lead edit during a held note, launch a clip, wrap and Return to Score. Undo and redo through empty Room and back.
2. **Taps and outputs** Open two returns with a known gain effect on the source. Move a Send across it and across the fader. Copy and retarget one, then remove it. Check Pre/Post response, automation, meters, mute and solo. Replace the source output. Confirm only the selected paths remain. Repeat for a Track and in a detached Mixer using the keyboard.
3. **Nested routes** Feed a later return into an earlier one. Attempt feedback via output, disabled Send, paste and move. Check that invalid actions change no history or audio. Exhaust capacity with valid edits, verify pending feedback, change an unrelated effect and Undo back to the audible state.
4. **Lifecycle** Rename a populated bus. Remove it during a long echo, then Undo during and after the 10 ms transition. Reuse its name for a new strip. Check that the mix switches promptly, restored effects start fresh, incoming routes fall back to Master and meters stay with the correct strips. Repeat with a directly named writer. Verify precise pending feedback and unchanged code. Save and reopen the authored project.

Use both lifetimes and Score-only, Clips-only and shared playback. Check main and detached keyboard focus, Escape during preview, audio-off editing, parked audio, project replacement, old peers and independent Blue Live. Log the application revision, profile, first affected frame, last confirmed operation, outcome and evidence location.

## Automated checks after implementation

The required routing tests exercise default capability negotiation. `BLUE_REQUIRE_LIVE_ROUTING_TESTS=1` makes missing prerequisites fail the suite. Use the full regression commands even when a targeted filter passes.

```sh
pnpm --filter @blue/data test
pnpm --filter @blue/data docs:api
pnpm --filter @blue/engine-client test
pnpm --filter @blue/app test src/main/live-mixer-reconciliation.test.ts src/main/live-mixer-history.integration.test.ts
BLUE_REQUIRE_LIVE_ROUTING_TESTS=1 pnpm --filter @blue/app test src/main/live-routing-workflow.integration.test.ts src/main/live-routing-controls.integration.test.ts src/main/live-routing-parity.integration.test.ts --maxWorkers=1
pnpm --filter @blue/app test:browser src/renderer/browser/live-routing.browser.test.tsx src/renderer/browser/live-mixer-history.browser.test.tsx src/renderer/browser/mixer-metering.browser.test.tsx
pnpm --filter @blue/app build:main
pnpm --filter @blue/app build:preload
pnpm --filter @blue/app typecheck:renderer
pnpm --filter @blue/app exec tsc -p tsconfig.host-tests.json
pnpm build
pnpm build:manual
pnpm test
pnpm lint
git diff --check
```

Finish with `pnpm --filter @blue/app build:renderer` if you ran standalone
main or preload TypeScript builds after `pnpm build`. Electron requires the
bundled preload. Run `pnpm --filter @blue/app verify:live-orchestra` with a
fresh package via `BLUE_ELECTRON_BINARY` for packaged verification.

Run `node packages/blue-app/scripts/verify-packaged-app.mjs --mixer-routing-keyboard`
against the same package. The PR workflow runs this check on all three
desktops with a null audio driver. It launches a new profile for each engine
mode and each Mixer arrangement. It checks focus after cancellation,
rename during simulated composition, Send preview rollback, moving a Send,
nested feedback prevention, accessible peaks, pending feedback and recovery
via the application history menu. Verify the native input method, actual
menu shortcuts and screen reader separately. Playwright drives Chromium
composition and invokes Undo and Redo through Electron's menu.

The [routing workload](../../docs/performance-testing.md#routing-workload)
selects the mixer plus simultaneous Apply measurements. Playback negotiates
routing automatically. Repeat with a fresh evidence directory at 48 kHz.

Archive [independent comparisons and deliberate mismatches](contracts/parity.md). For controlled device work use the [mixer measurement runner](../../docs/performance-testing.md#measure-edits-to-a-running-mixer). Set `BLUE_LIVE_MIXER_DEVICE_EVIDENCE_DIR` to a separate absolute evidence directory for each matched profile. Between prepare and verify, collect the packaged paired trials per the [measurement protocol](contracts/parity.md#controlled-measurements).

```sh
export BLUE_LIVE_MIXER_DEVICE_PROFILE=1 BLUE_LIVE_MIXER_ROUTING=1 BLUE_LIVE_MIXER_DEVICE_RATE=44100
BLUE_LIVE_MIXER_DEVICE_MODE=prepare pnpm --filter @blue/app test:performance:engine
BLUE_LIVE_MIXER_DEVICE_MODE=verify pnpm --filter @blue/app test:performance:engine
```

Record pass, measured failure, inconclusive setup or collection error by profile. Keep the [existing metering failure](../131-dynamic-orchestra-crud/quickstart.md#local-validation-limits) visible. No previous qualification carries over automatically.


## Implementation record

This record captures results before the 10 ms transition policy. Retain it as historical evidence and rerun the applicable comparisons for current builds.

T001 · Baseline `ced137f0e` on codex/clip-launcher, clean checkout. Scope through T034, with routing opt-in for tests. No known failing baseline jobs. Original contributions in the existing data, engine, client and application license scopes. No copied Java implementation, dependency, third-party source or format change.

T002 · Reproduced pending Room and Send edits in both engine lifetimes on the staged macOS arm64 sidecar (SHA-256 `11f05584c7c4dbbdd3071771db9de0863c11baedcb831e22d96aadf5676d7505`, protocol 2, Csound 7.1.0 double, null DAC). Four legacy cases passed. Both capability-required workflow cases failed as expected with routing unavailable before integration. The fixed mixer, shared voice layout and Apply remained active.

T004 · Stock CI verifies matching CLI, shared library, SDK and plugins on the three platforms, builds the sidecar and requires live Orchestra tests in the acoustic workflow. Packaged smoke runs the Orchestra edit script. Retain these checks and the independent legacy playback profile.

### Room MVP through T034

Use the staged sidecar built from this worktree with a matching Csound CLI, SDK, runtime and plugin directory. Run the following from the repository root. Use a peer without the routing capability to check the fixed mixer.

```sh
BLUE_REQUIRE_LIVE_ROUTING_TESTS=1 \
  pnpm --filter @blue/app test src/main/live-routing-workflow.integration.test.ts src/main/live-routing-controls.integration.test.ts src/main/live-routing-parity.integration.test.ts --maxWorkers=1
```

- On macOS arm64 with stock double Csound 7.0 and 7.1, the null-device tests exercised the dry start, Room, ReverbSC, two Post Sends, an amount change, Apply, launch, Return and a loop wrap in both engine lifetimes. Always On also reversed the edits through the empty return, waited for the released processor and restored the mix with a fresh meter owner. A saved startup Send retained its binding after another return was added.
- At 48 kHz stereo and 64 frames per block the independent single CSD matched the complete captured master through a finite delay tail and a silent suffix. The test uses a finite delay for exact silence and the workflow separately loads ReverbSC. It covers a −6 dB source, two dry paths, zero and nonzero amounts, disable and restore. Delaying a Send one block, routing it temporarily to Master, moving it before the fader and clearing effect state each broke the match. The [native probe](research.md#native-scheduled-audio-probe) covers the alternate layout and coincident Apply.
- The project history and Chromium tests cover destination-first Add, cancellation, preview rollback, Library insertion, undo/redo, save/reload and both Mixer hosts. The client and native tests share byte fixtures. Main tests exercise declined startup, uncertain publication, stale owners, independent work and delayed meter frames.
- At the T034 checkpoint only installed automation bindings could run. See T072 below for the subsequent runtime binding work. Full device timing and cross-platform release qualification remain open.

### Room follow-up checks

- T069 checks a 128 MiB routing scratch pool at its exact boundary and one frame past it. A legal larger layout keeps fixed Mixer playback. This budget applies to optional per-strip storage.
- T070 verifies startup slot, incarnation, destination, enabled state and chain ownership before binding. A stale peer or a misplaced token cannot publish a meter or receive a control.
- T071 compares the first enabled block of an initially disabled Send to independently rendered dry and full-gain audio. Its gain starts at one block of the existing 5 ms gate ramp. All 14 focused generation and reference checks passed with stock 7.0. The four sidecar workflow and parity checks passed on each of 7.0 and 7.1.

## Routing verification

2026-12-13, local changes on `f54f240ce`. Original changes in the existing
license scopes. No imported code, new dependencies or edits to third-party
compositions. Preserve the [release checklist](../../docs/release-guide.md#blue-300-desktop-acceptance)
for checks shared with earlier specs.

- **SC-001.** The three required routing suites passed 33/33 on macOS
  arm64 with Csound 7.1 and Linux x64 with 7.0 and 7.1. The stress case
  crosses both rates, both lifetimes and Score, Clips and shared playback.
  Each profile adopts 100 edits and reversals in one engine generation.
  A separate right-channel timing signal checks every attack sample up to
  the last edit, including across loop wraps and shared Return. Silence in
  place of an attack fails the comparison. Pause, seek and Apply are
  exercised after the edit series. Automation and held tails have separate
  cases. This does not measure callback deadlines.
- **SC-002.** Each Send retarget profile compares the full capture with one
  stock double WAV, then checks that the authored Disk render changes and
  matches a saved and reopened project exactly. The four Score profiles
  also pause, seek and resume while the return runs. Separate tests cover
  named input, cancellation-sensitive sums, cross-fader moves, gates,
  restoration, delayed tails, automation and the silent suffix. Deliberate
  timing, destination, tap, gain, ordering, duplicate-path and state errors
  fail comparison. Local stock capture archives for the earlier parity
  matrix are under `/tmp/blue-routing-final-70` and
  `/tmp/blue-routing-final-71`. These are temporary. The native
  coincident Apply check below adds independent relocated media replay.
  A routing edit uses the running Score range plus the accepted mixer tail.
  Changing the authored end from 4.5 to 5 seconds alongside a 2-second
  tail gave a 6.5-second run, so range changes require separate verification.
- **SC-003.** History tests reject stale moves and invalid companion edits
  atomically. Both hosts use session-scoped Send selection. The dialog
  owns the temporary choice, dismisses on cancel or session change and
  restores focus to the opener or a surviving control. Binding revisions
  reject obsolete display frames. Slot reuse starts with fresh peaks.
  Chromium passed 44 checks with one skip across five routing, history,
  metering and instrument suites. Capability and bridge tests passed 150
  with four skips. Confirm focus, IME and accessible feedback in native
  windows on the candidate builds. An installed automation channel follows
  a move. A compatible engine can also adopt newly automated lanes.
  Older engines retain pending feedback for those lanes.
- **SC-004.** Both 48-insert device profiles produced **PREPARED** at
  44.1 and 48 kHz. Five receipt tests and 14 runner tests passed. The
  64-strip stereo metering benchmark at 44.1 kHz and ksmps 32 previously
  took 124.145 µs against 72.562 µs. The block power implementation took
  12.067 µs on the same Release workload. A concurrent Debug run exceeded
  the separate telemetry budget (1.15 µs against 1 µs). The isolated
  native run passed 18/18. Neither benchmark replaces paired physical
  callback, continuity and CPU measurements. The earlier silent buffer
  in [Spec 130](../130-live-mixer-effects/quickstart.md) remains unresolved.

The workspace build, data API docs, host and renderer type checks, native
staging, workspace tests and lint passed. The earlier workspace run passed
7,704 app, 3,879 data, 175 engine client and 61 CLI tests with 280, 61,
zero and six skips respectively. All 24 native unit tests passed. Earlier
runs exposed a missing test double, a stale clipboard expectation and a
disk-full failure writing the fixture manifest. After correcting the tests
and freeing build space the full run passed. Running Electron directly
after the standalone TypeScript build failed to expose the preload API.
Rebuilding the renderer bundles the sandbox-compatible preload.

The fresh unsigned macOS arm64 package passed Mixer Add, Undo and Redo.
Both the bundled development build and the packaged app passed the Orchestra
draft, failed Apply, detached shortcut recovery, disable/enable and history
checks across loop wraps in both lifetimes with the null driver. The hosted
checks for `f54f240ce` predate these routing edits. The updated workflow
still requires a run on the candidate, including native Windows.

### Review follow-up

The engine and app use the existing batch automation transport. The new
`live-mixer-route-automation-v1` capability allows new returns and Sends to
join at the current beat. Peers without it still report an unbound lane as
pending. No project format changes or third-party media were needed.

- **T040, T072 and T081.** In `live-routing-controls.integration.test.ts`, remove
  an automated return and Send before playback, start dry, then Undo, Redo
  and Undo. Compare the first and settled samples on both channels. Move
  the tap, edit the curve, then disable automation and confirm fixed gain.
  One clean stock CSD now matches every sample on both channels from
  startup through the curve edit, release to fixed gain, instrument tail
  and silent suffix. Replay uses the authored mixer snapshots and the
  effective frames. The reference evaluates return level and pan, and
  recognizes a Send curve edit even when the route and fixed level stay
  the same. Separate tests cancel a staged graph and reuse a Send token
  with a new incarnation.

  To retain evidence, set `BLUE_SHARED_TEST_CAPTURE_ROOT` to a fresh
  absolute directory before running the required routing tests. The test
  selects Send token 1024 via `BLUE_LIVE_MIXER_SEND_CAPTURE_TOKEN` for
  the duration of its verification capture. The engine records changes in
  preallocated storage and exports `audio.raw.send.tsv` after a complete
  Master capture. Each row gives the absolute block start in frames, Send
  incarnation and applied amount. An absent Send has incarnation zero.
  The test checks the incarnation across Undo and Redo. No trace values
  supply the reference gains. The flag is unnecessary for normal playback.

  In one macOS 48 kHz run the Send changed from 0.5 to 0.25 at frame
  22,400 and returned to fixed unity at 32,512. Delaying either edit
  separately by 64 frames produced the first mismatch at its original
  frame. Actual frames vary by run. The test also requires nonzero release
  audio and checks every sample from 3.5 seconds after Play through the
  final block for exact silence.
- **T061 and T073.** `LiveMixerRoutingAudioTests` writes an original WAV
  and relocates it independently for live playback and a stock CSD. At
  48 kHz and 64 frames per block, routing and Apply both took effect at
  frame 512 in that order. All 2,048 frames matched on all three channels,
  including the delayed tail through frame 1,727 and 320 silent frames.
  Delaying the route by one block first differed at frame 704.
- **T077 and T078.** Fresh Sends open with the existing 5 ms gate, as do
  re-enabled Sends. The Master correction still covers abrupt removal.
  The 256-channel host test checks native lane values and incarnations
  without allocating Csound meter channels for the return pool.
- **T079 and T080.** The Send editor discards a pending preview on external
  amount changes and rejects failed pointer capture. Chromium exercised
  external updates, late acknowledgements, clip labels and resets. Native
  keyboard, IME and assistive-technology checks remain open on release hosts.

The [desktop acceptance checklist](../../docs/release-guide.md#blue-300-desktop-acceptance)
also covers the open physical playback, live effects, Orchestra and scheduling
checks. Keep the original macOS silent-buffer failure in the record. The new
functional results do not resolve it or establish the paired CPU budget.

#### Verification after the review

- The workspace build and tests passed, including 7,705 app tests, 3,884
  data tests, 175 client tests, 61 CLI tests and 24 native unit tests. The
  ordinary run skipped 281 app, 61 data and six CLI tests. Required routing
  suites ran separately with the native sidecar. Lint, host and renderer
  types, the manual, data API docs and whitespace checks passed.
- On macOS arm64 the unsigned package passed Mixer Add, Undo and Redo.
  Both engine modes passed draft, failed Apply, detached shortcut recovery,
  disable, enable and history checks across loop wraps. A separate Electron
  run confirmed that a detached Track opens the actual Csound compiler
  diagnostic and can be reopened. Chromium passed 116 Clips checks and
  41 targeted renderer checks with one existing skip.
- On Linux x64 both stock 7.0 and develop 7.1 passed the native Score
  reconciliation, original host, Mixer revision, routing audio and Orchestra
  order tests. The first 7.1 app run stopped during a Csound compile with
  no test verdict. Rerunning the same build passed all 34 checks.
- The three routing suites passed 34 tests on macOS with Csound 7.1
  and Linux with 7.0 and 7.1. After adding the dynamic return comparison,
  the 18 parity and control checks passed again on macOS and Linux 7.0.
  The final fixed-value restoration assertion ran on macOS and Linux 7.1.
  All sidecar runs here used null audio.

#### Phase 11 verification

- **T081** passed with the native sidecar on macOS arm64 with Csound
  7.1.0 and Ubuntu 24.04 x64 with 7.0.0 and 7.1.0. The three required
  routing suites passed all 34 cases on each runtime. Stock Linux ran
  parity and controls, then workflow and controls with stricter trace
  assertions. Linux 7.0 passed all 44 performed mixer and shared reference
  tests. Linux 7.1 passed 19 performed mixer tests. Use the stock host
  for the nine shared reference cases that require 7.0. Local evidence
  for the example above is under `/tmp/blue-132-t081-evidence` on the
  Mac and is temporary.
- **T082** is tracked under [physical audio qualification](../../docs/desktop-audio-qualification.md#physical-audio). Both rates produced **PREPARED** in
  `/tmp/blue132-t081-perf-44100` and `/tmp/blue132-t081-perf-48000`
  on the Mac. There are no device verdicts for this pass. Retain the
  [Spec 130 silent buffer](../130-live-mixer-effects/quickstart.md)
  at frame 77,056. The existing scheduler trace observed a clean run
  and cannot explain the missed buffer. The [Round 1 diagnostics](../130-live-mixer-effects/quickstart.md#round-1-diagnostics-after-add04245b)
  confirmed that two deliberately induced silent callbacks passed the deadline
  and overload checks. Use raw PCM and simultaneous device and producer
  observations for the 48 kHz reproduction required by T085.
- Both routing workloads prepared again on the Round 1 diagnostic build
  based on `add04245b`. With double Csound 7.1 `af9c7fcbb`, the engine ran
  the unedited `direct.csd` orchestra and score through null output. The
  complete stereo Master matched an independent double WAV from the stock
  CLI byte for byte at 44.1 kHz (705,664 frames) and 48 kHz (768,064 frames).
  These are baseline comparisons. The matched physical routing edits and
  CPU measurements still require device runs.
- **T083 and T084** use an unsigned macOS package and a Linux directory
  package under Xvfb from work in progress on `f54f240ce`. The packaged
  probes found double Csound 7.1.0 and stock 7.0.0 respectively, reported
  a ready host and advertised both routing and optional route automation.
  The Linux package was rebuilt after installing the local Electron
  distribution to include its license and Chromium notices. Four fixed
  mixer fallback cases passed on macOS. These checks do not establish
  Windows support for this revision or native accessibility acceptance.
- The initial macOS workspace run exhausted disk space. The Channel
  Bridge gate and Clips capture also failed in that run. After clearing
  the generated test cache, all 18 Csound integration tests and the
  workspace suite passed sequentially, including 24 native unit tests
  and 3,885 data tests. The focused Chromium run passed 21 with one skip.
  The workspace build, data API docs, native artifact checks and all 81
  release workflow checks passed.
- A packaged Orchestra check timed out during rapid Undo and Redo.
  A separate repeat also timed out during application shutdown. The
  renderer regression reproduces an IPC receipt advancing the revision
  before the corresponding assignment snapshot. The workbench now tracks
  the last applied publication separately and accepts the snapshot once
  in either order. The package check waits for both the engine and
  detached checkbox at each transition.
  On both rebuilt packages, the Orchestra workflow passed twice in
  both modes. The four packaged Mixer keyboard configurations also
  passed on each platform, including the history revision and running
  session assertions. The IPC, history router and project store suites
  passed 86 tests. Chromium composition and direct Electron menu actions
  still leave OS input methods, native accelerators and screen readers
  for desktop qualification.
- A subsequent low-space run failed two cache-budget tests and the
  separate mixer manifest capture. The stretch tests now simulate
  sufficient free space for mock workers and exercise zero free space
  separately. The focused suite passed 43 tests with one skip.
  The temporary unsigned macOS package was discarded after verification
  to make room for the final app run.
  The final app run passed 7,708 tests with 281 skipped, including a
  successful rerun of the mixer manifest capture.
