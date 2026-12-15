# Spec 133 validation guide

Use the clip-launcher worktree root. These are acceptance procedures for the implementation. The proposed project-performance suites must exist before reporting results.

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
pnpm --filter @blue/app test src/main/project-performance.integration.test.ts src/main/project-evaluate.integration.test.ts src/main/project-performance-parity.integration.test.ts --maxWorkers=1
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
5. **Roll.** Set a custom scale, template and non-default note fields. Focus another MIDI assignment. Press a pitch header and a note, Shift-draw, then drag a selected group up and back. Check the grabbed note, smooth same-row motion, resize, Escape, blur, release outside the window and closing the panel. Check both Track and direct Orchestra contexts. Stop audio, draw silently, commit, Undo and Redo. Confirm one edit and no playback or history entries from previews.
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
