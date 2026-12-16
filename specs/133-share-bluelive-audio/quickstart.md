# Spec 133 validation guide

Use the clip-launcher worktree root. These are acceptance procedures for the implementation. Run the project performance suites with the matching CLI, library and plugins.

## Setup

Use workspace pnpm, Node, the existing native build toolchain and stock double Csound 7 SDK, runtime, CLI and matching plugins. Use the [stock workflow](../../.github/workflows/audio-clip-correctness.yml) for platform prerequisites and engine paths. Install the existing Chromium test dependency and configure a working output device for the desktop pass.

```sh
pnpm install --frozen-lockfile
pnpm build
pnpm --filter @blue/app engine:prepare
pnpm verify:native-workspace
pnpm --filter @blue/data test src/live-data.test.ts src/live/blue-live-trigger.test.ts src/sound-objects/piano-roll-audition.test.ts
pnpm --filter @blue/engine-client test
pnpm --filter @blue/engine-native test
pnpm --filter @blue/engine-native test:integration
pnpm --filter @blue/app test src/main/project-audio-coordinator.test.ts src/main/project-performance.test.ts src/renderer/tests/blue-live-trigger-controller.test.ts src/renderer/tests/midi-note-router.test.ts src/renderer/tests/gesture-history-integration.test.tsx
pnpm --filter @blue/app test:browser src/renderer/browser/project-performance.browser.test.tsx
```

Run the following in a POSIX shell or Git Bash. Set TARGET_ID to the installed build target such as darwin-arm64, linux-x64 or win32-x64. Use the stock workflow's environment for each platform. Run again with the CI-pinned older sidecar supplied as BLUE_OLD_ENGINE_PATH and the dedicated legacy test enabled.

```sh
export TARGET_ID="${TARGET_ID:?Set the staged platform ID}"
export BLUE_ENGINE_PATH="$(node -p "require('node:path').resolve('native/blue-engine/dist', process.env.TARGET_ID, process.platform === 'win32' ? 'blue-engine.exe' : 'blue-engine')")"
export BLUE_REQUIRE_SHARED_PLAYBACK_TESTS=1
export BLUE_COMPARE_SHARED_PCM=1 BLUE_COMPARE_SHARED_STEM=1 BLUE_COMPARE_SHARED_PROCESSED=1
export BLUE_SHARED_TEST_CAPTURE_ROOT="$(node -p "require('node:fs').mkdtempSync(require('node:path').join(require('node:os').tmpdir(), 'blue-133-'))")"
pnpm --filter @blue/app test src/main/project-performance.integration.test.ts src/main/project-evaluate.integration.test.ts src/main/project-performance-parity.integration.test.ts src/main/engine-session-ownership.integration.test.ts --maxWorkers=1
pnpm --filter @blue/app test src/main/shared-playback-parity.integration.test.ts src/main/shared-playback-compatibility.integration.test.ts --maxWorkers=1
pnpm --filter @blue/app dev
```

Require actual cases and the artifacts in the [verification contract](contracts/verification.md). A skipped case supplies no acceptance evidence.

## Hands-on pass

Repeat in both modes using Power's context menu. Begin each independent scenario with a clean project copy. Check both the main window and supported detached editors.

1. **Live set.** Start with no Tracks, two enabled Orchestra assignments and two Live Space GenericScore cells on different instruments. Give each a short audible note. Save a set and a second set with one cell disabled. Use a historical copy with enabled command-line override. Inspect Power, Live Space and Live Code. No separate engine controls or Options should appear. Power on, leave transport stopped, trigger selected and enabled cells with keyboard shortcuts and recall the sets. Check one startup and no timeline playback. Save a copy and confirm old command fields survive unchanged.
2. **Layered performance.** Use the [shared playback fixture](../129-shared-score-clips-playback/quickstart.md) with a Live cell targeting an enabled instrument. Play Score, launch a Clip, trigger the cell, return to Score and stop transport. Confirm continuing notes, mix, playhead and retained explicit Power. Repeat from a cold automatic start. Confirm release after final use. Try an invalid batch, an incompatible stock Score join and a failed start. Verify the original music survives and retry works.
3. **Inputs.** Arm Repeat at 120 BPM every two beats. Change tempo and sets, then disarm. Hold a matching note on hardware and Virtual Keyboard. Change focus and Apply an edited instrument. Release one input and disconnect the other. Exercise Direct Channel and All Notes Off during looping. Verify [scoped release](contracts/engine.md) and project replacement during pending work.
4. **Live code.** Use Cmd/Ctrl+Enter in all three editors with transport parked, Score, Clips and combined playback. Evaluate a harmless orchestra definition and a valid project score note in their respective editors. Try a syntax error in a disposable project. Verify Output, no duplicated submission, explicit recovery and no unexpected project edits. Repeat while off and confirm that powering up does not submit earlier text.
5. **Roll.** Set a custom scale, template and non-default note fields. Focus another MIDI assignment. Press a pitch header and a note, Shift-draw, then drag a selected group up and back. Include a chord, a staggered overlap, an unselected overlap and a note starting exactly when the grabbed note ends. Check that only the grabbed note and directly overlapping selected notes sound together, that all selected notes move, and that each retains its own fields. Check smooth same-row motion, resize, Escape, blur, release outside the window and closing the panel. Check both Track and direct Orchestra contexts. Stop audio, draw silently, commit, Undo and Redo. Confirm one edit and no playback or history entries from previews.
6. **Access and recovery.** Use keyboard navigation, IME composition, screen reader status and failure recovery. Switch projects during a pending gesture. Check a fresh powered project has no inherited note, Repeat or evaluation. Repeat against packaged applications on the three supported desktops.

## Final checks

```sh
pnpm --filter @blue/data docs:api
pnpm --filter @blue/app build:main
pnpm --filter @blue/app build:preload
pnpm --filter @blue/app build:renderer
pnpm --filter @blue/app test:browser
pnpm test
pnpm lint
pnpm build
pnpm build:manual
git diff --check
```

Record results by SC identifier, version, mode and platform. Keep any missing physical or user observation explicitly open. Do not mark release checklist items from hosted results.

## T031 development evidence (macOS arm64, 2026-12-14)

- **SC-001** The Release sidecar and installed Csound 7.1.0 with null output passed six explicit Power cases across Always On and Render on Play. Zero Tracks, shared Score with Clip takeover and Return, and stock-only compatibility each used one startup. The harness checked rejected input, three distinct starts, delayed timing, completion and unchanged saved project content. The compatibility and existing playback parity suites also passed (59 tests).
- **SC-005, initial** With BLUE_COMPARE_SHARED_PCM=1 the two zero-Track cases compared every stereo Master sample from frame zero through 720 ms past the first activation against an independent score in the project's disk CSD. At 44.1 and 48 kHz the comparison was exact including silence and releases. This covers the deterministic fixture only.
- Run the main integration files project-performance, shared-playback-compatibility and shared-playback-parity using the native test configuration above. The engine contract records the separate stock 7.0.0 and installed 7.1.0 probes. These software checks leave packaged devices, physical listening, other platforms and the later full performance matrix open.

### Phase 8 regression checks

The project-performance integration suite now has eight real-sidecar cases. All eight passed on macOS arm64 with both installed 7.1.0 and stock 7.0.0 libraries using null output. Automatic Play followed by Stop kept all three Live voices through the final receipt, including the delayed onset. Render on Play then closed automatically. Always On and explicit Power accepted a new selected trigger. Mixed valid and missing targets rejected together. Direct Join on Live-only audio left the host playable. The compatibility suite passed 53 cases, including rejection of a partial peer and propagation of an unrelated preparation failure.

For SC-005 the reference command uses the installed csound CLI. The stock-library rerun checks the sidecar against the same reference, not a separately installed stock CLI. No physical device claim follows from these runs.

### Phase 9 regression check

The controller test suspends a Java-backed trigger, replaces its audio generation and starts another suspended trigger. The older completion returns stale, a third same-session trigger stays busy and only the newer batch reaches the engine. All eight installed-runtime cases passed again after this change.

## Completion checks on macOS arm64

**SC-002 (T041).** On macOS 27.0.1 with double Csound 7.1.0 (`d0a1283e`) and the null driver, the focused ten-file run passed 187 tests. The shared controller's fake clock submitted exactly 32 armed periods and skipped busy and missed deadlines. In each lifetime the Release engine started and finished 200 distinct overlapping voices in 100 pairs, retained the second owner after releasing the first, and cancelled delayed work on panic. The MIDI router, service, lifecycle, hardware parity and set history tests used synthetic input. A physical keyboard, device removal and driver continuity remain open in [desktop qualification](../../docs/desktop-audio-qualification.md).

**SC-003 (T048).** Each runtime below passed 13 evaluation cases including the Phase 10 ordinary playback check. The three editor sources submitted valid and invalid text in each of parked, Score, Clip and combined playback, in both modes (48 requests). The tests distinguish submitted score text from a successful orchestra compilation, inspect diagnostics, and check stale owners, lost replies, explicit exit and recovery after child loss. Active audio did not restart on an ordinary syntax error. The renderer now projects Live status from the accepted Project Audio snapshot. There is no second Live status subscription or process.

**SC-004 (T059).** Six real-engine cases per runtime covered header, body, Shift-draw and vertical change in both modes with frequency, pitch-class and MIDI encoding. Captures checked pitch and gain against the template and note fields, the release tail and continuing 220 and 415 Hz Score and Clip components. The focused runs passed five data tests, 58 app tests and eight Chromium cases including cold editing and ten same-row movements. These observations cover generated audio and event ownership. Physical listening remains open.

**SC-005 (T060, T064).** The macOS arm64 Release engine (native revision `ab4f7a0f2`, SHA-256 `33e31e6569b3cc07c8f8652457fcb05fc6901d78578e1590d72c0b65a8cceca5`) passed the Project Audio step from the workflow locally. Both CLI and library used the matching double runtime and opcode directory in each run. Node 26.13 and pnpm 12.8.1 ran the case-count checks.

| Runtime | Native | Performance | Evaluate | Parity | Ownership | Skipped |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Stock 7.0.0, 67fc4649 | 13 | 18 | 13 | 10 | 3 | 0 |
| Installed 7.1.0, d0a1283e | 13 | 18 | 13 | 10 | 3 | 0 |

Each mode passed single-render comparisons for shared 44,100/64 and 48,000/64, zero-Track 32,000/32, stock-only 48,000/64 and a layered automated return. Comparisons start at frame zero and include releases, earlier and applied definitions, evaluated score input and unchanged normal exports and project history. A decimal conversion at half a control period initially moved some 48 kHz events by a block. The disk fixture now preserves the intended rounding at that boundary. The independent named-note fixture uses an explicit release opcode because stock 7.0 ignored a negative named disk event. No captured silence is trimmed.

Two stock 7.0 faults surfaced. After an explicit exit the original shutdown timed out. Blue now waits for the lifecycle owner to request shutdown and destroys the instance on the performing thread for this exit on 7.0 (upstream fix [a21d398e1](https://github.com/csound/csound/commit/a21d398e1)). Both native exit cases destroy and recreate the engine. Growing the instrument table while user-defined opcodes are active can crash 7.0 during cleanup ([Csound #3540](https://github.com/csound/csound/issues/3540)). The deterministic fixture uses available instrument slots. A separate process-loss test verifies failure and fresh Power. Arbitrary code remains unscreened and is never retried.

**Validation (T065).** The workspace build covered main, preload, renderer and host test type checks. Native workspace verification, data API generation, all 37 manual chapters and whitespace checks passed. Lint passed with 130 warnings and no errors. Native tests passed 27 unit and 28 integration cases. Chromium passed 325 with four skipped. The workspace run passed 188 engine-client, 3,920 data, 62 CLI and 7,706 app tests. The default filters skipped 61 data, six CLI, 324 app and one script case. The required engine suites ran separately with skips treated as failures. The existing playback compatibility and parity run passed 60 and skipped the dedicated older engine check, which passed separately against the pinned TCP peer from `2e83c3115`. These results establish local functional coverage. Hosted Linux and Windows runs, performance acceptance and physical devices remain unverified.

Initial runs caught stale toolbar expectations, a timeout on explicitly ended audio, a fixture type error and the rounding issue above. After fixing those, an overlapping build removed the generated data entry point during test collection. Running build and tests separately passed. Package verification also caught a stale staged engine revision before packaging. The final package used matching inputs.

**Phase 10.** A detached Chromium editor showed one local message on Ctrl+Enter while off, retained focus, skipped evaluation during a synthetic composition, and submitted once on a fresh command. The ordinary realtime case compiled an instrument, observed its submitted score event on a control channel, then received a compiler failure without losing playback. Client tests covered stale queued work, unrepresentable strings and missing or malformed acknowledgements. Blue reports an uncertain outcome after loss of acknowledgement and never retries the submission.

**SC-004 (T074–T076).** Chromium exercised a three-note selection with two sounding notes and a single group edit. Real engine captures in both audio modes verified simultaneous 300 and 200 Hz attacks, replacement at 350 and 225 Hz and independent release while the 250 Hz preview, Score and Clips continued. The Project Audio checks passed on Csound 7.0 and 7.1 (13 native and 44 desktop cases each), including device replacement and all three pitch formats.

**Review regressions (SC-004, SC-005).** On macOS arm64 the Project Audio workflow step passed all 15 native and 45 desktop cases on each of stock 7.0.0 and installed 7.1.0. The exit probes exercised late Orchestra status after Stop and synchronous compiler exit with teardown on a different thread. In both audio modes the Track test cleared a startup instrument, rejected a new MIDI attack, released the held note, checked Piano Roll fallback and restored the Track through Undo. An Electron 44.9.1 reload probe accepted the new document's first Evaluate while rejecting duplicate and stale requests. Focused tests covered failed chord release and retry, and verified that a rejected Repeat change preserved the saved flag, dirty state and Redo.

**Concurrent shutdown and editor regression checks.** The macOS arm64 Release build passed all 61 native cases. The updated workflow step passed 19 native and 45 desktop cases on each of stock 7.0.0 and installed 7.1.0. All eight exit cases completed ten consecutive runs each on 7.0. The competing compile probes hold the terminal block after a real exit and intercept a subsequent compiler entry before it could hang. The mixer initializer case uses a real exit. On the pinned 7.0 runtime, synchronous `exitnow -300` returned 212. The negative-status test substitutes a fatal -2 after that jump to exercise the same ownership rule. Chromium confirmed that Cmd/Ctrl+Enter on a whitespace-only line leaves text and caret intact. The 56 Live panel tests ran without React update warnings.

**Ordinary Score mixer follow-up.** A 4.25-second delay reproduced loss of the engine connection in the four-second mixer fixture. The source now outlasts the existing 15-second test deadline. The same delayed check passed with exact sample comparison. An additional ordinary Score exit probe timed out on 7.0 before extending the block boundary to that mixer. The expanded native suite passed all 62 cases and the nine exit cases passed ten consecutive runs each on 7.0. The stock 7.0 mixer suites passed six parity cases and all 47 cold mixer cases.

**Terminal block checks.** On macOS arm64 with stock Csound 7.0 and 7.1, all 63 Release native tests passed. The Project Audio workflow step passed locally on each runtime with 21 native and 45 desktop cases. Each of the 13 Evaluate cases passed ten consecutive runs on each runtime. On 7.0, the ordinary Score probe submits a live exit event, holds the last block and verifies that racing and subsequent Score commands never enter Csound. Separate probes cover recompile and restart after exit, ended-session receipts for pending compiles and opcode registry access after recoverable and fatal failures.

The block boundary in 7.0 can delay the next audio block during a live compile. Check for audible interruptions on controlled devices with live Orchestra edits and new mixer effects at small buffers. These software checks do not establish device timing.

**Live-only Power regression (SC-001).** A legacy project with an empty Global Score and five BlueSynthBuilder chorus helpers reproduced the Global Score rejection in both audio modes. With stock 7.0.0 and installed 7.1.0, explicit Power started one host and kept Score stopped. The selected five-note GenericScore cell and the enabled eight-note Piano Roll cell each produced a signal above the idle level in the Master capture. The synthetic fixture checks that numbered and named helpers initialize once, with a separate instrument number reserved for the disk render end. These checks used null output.

**SC-006 (T066, partial).** An unpacked macOS arm64 beta.7 development build from `42c38b88a` (app.asar SHA-256 `4d3f07c875a6b8500bff07d433ce9cafb56fe02832266396c5178befb840e0c0`, engine SHA-256 `1ecb28baca07c84f3202275b4e9f74e3e03395447978b082b903c3e75d750021`) passed the metadata, resources, project round-trip and incompatible-engine smoke checks. In disposable profiles with the null test driver at 48 kHz and 64-frame blocks, Playwright exercised keyboard Power in Render on Play and changed the mode to Always On in a second run. Cmd+Enter while off in Render on Play displayed guidance and left audio off. Each run showed one Power control, stopped transport, disarmed saved Repeat, successful Trigger, explicit arm and All Notes Off. Cmd+Enter sent a bad opcode and then a successful recovery print. Csound printed the test instrument's initialization marker on a held pitch key and Shift-draw, and the editor added one note. Power off returned to idle. Without the test profile the null driver was rejected with device guidance as expected.

This was a development snapshot. Physical listening, native MIDI removal, IME, screen readers, musician observation, and matched packaged candidates on macOS, Linux and Windows remain open in [desktop qualification](../../docs/desktop-audio-qualification.md). No release row is signed off.

## Pre-generated SoundObjects (SC-007)

1. Run `pnpm --filter @blue/data test src/score/runtime-score.test.ts src/score/shared-patterns.test.ts`. Compare deterministic JavaScript, JMask, PatternObject and TrackerObject notes with ordinary generation. Check placement identity, solo, Track routing, pickups, failure, cancellation, capacity and reusing output through a reader extension.
2. With a Release sidecar set `BLUE_ENGINE_PATH` to the executable and `BLUE_REQUIRE_SHARED_PLAYBACK_TESTS=1`. Run `pnpm --filter @blue/app test src/main/project-performance.integration.test.ts --maxWorkers=1`. The JavaScript case measures a held 200 Hz Live note on the right and a generated 300 Hz phrase on the left. Check that the Score is silent before Play, sounds on both plays and sounds again after a backward seek to beat zero. Confirm one owner, one engine start, no repeated setup on seek and unchanged XML.
3. Where available, open a copy of `01.blue` from demo2026. Turn on Power, then Play, Stop, Play and Stop. Repeat with a soloed instrument 1 Piano Roll at beat 40 containing a pickup at local beat −0.25. Set the render start to beat 40. Confirm that Play starts the timeline and Stop leaves Live ready on the same engine.

On macOS arm64, a local null-device probe captured nonzero master PCM on both plays in each case. RMS was approximately 0.0065 and 0.0067 for the saved project and 0.0537 and 0.0531 for the in-memory solo variation. The probe did not save either project. The portable test uses a synthetic phrase and requires no demo files. These captures do not qualify physical devices or packaged builds under T066.

The two focused data files passed 71 tests. The project-performance suite passed all 19 tests on each of Csound 7.0 and 7.1. The compatibility suite passed 56 cases with the current sidecar and its remaining negotiation case with a legacy sidecar. Workspace tests, lint, the data and main builds, host test type checking and data API documentation passed.

### Adding a Piano Roll during playback (US1 scenario 6)

Use `rhythmic/01.blue` where available. It has an empty Global Score, six generated insert helpers and several JavaScript phrases. Press Play, keep Power on and add an empty Piano Roll at bar 8. For instrument 1 choose MIDI under Pitch Generation and enter C6 at the start of the roll with a negative AMP value. Listen at bar 8, stop, set the start to bar 8 and play again. Expect one audio session and no Live-only warning.

A macOS arm64 null-device check used an in-memory copy with a counter in instrument 1 for the added pitch and amplitude. The engine applied the empty roll and the note as separate edits while running. The counter advanced at beat 28 on the first pass and again on replay. The same engine stayed open. Separate null-device captures with the original instrument code measured master RMS of 0.058 and 0.061 across two plays of the saved project and 0.067 and 0.051 with just the C6 roll soloed. No changes were saved. The portable fixed-layout test covers numeric and named helpers and checks both start exactly once. All 20 project-performance tests passed on Csound 7.0 and 7.1.
