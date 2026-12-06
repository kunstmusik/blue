# Validating standalone launcher controls and feedback

These are acceptance steps for Feature 127 once implemented. Record the tested revision, OS, engine capability, sample rate and results here. The 3.1 media and waveform release fixes have separate evidence in [Spec 126](../126-audio-clip-tempo-sync/quickstart.md).

## Baseline (T001)

- **Revision**: `68851bef494daa446370b0200b28976e072a158d` (`codex/clip-launcher`)
- **Host**: macOS 27.0.1 (`Darwin 27.0.0`, arm64)
- **Stock Csound 7 runtime**: Csound 7.0 (double samples, Dec 5 2026, commit `1a2665f95a96996a24049d18a6bc7e8a24914693`) available and passing RuntimeScoreClips acoustic/engine checks at 44,100 Hz and 48,000 Hz.
- **Native v5 baseline (`ctest --test-dir native/blue-engine/build-darwin-arm64-release -C Release -R 'RuntimeScore(Reconciliation|Protocol|ClipsCsoundIntegration)Tests|EngineCapabilitiesTests' --output-on-failure`)**:
  - `EngineCapabilitiesTests`: Passed (0.14 s)
  - `RuntimeScoreReconciliationTests`: Passed (0.02 s)
  - `RuntimeScoreProtocolTests`: Passed (0.01 s)
  - `RuntimeScoreClipsCsoundIntegrationTests`: Skipped inside sandbox (passed all checks unsandboxed via `test_csound_integration --runtime-score-clips-only`, exit 0).
- **App v5 baseline (`pnpm --filter @blue/app test src/main/clip-playback.test.ts src/main/ipc/main-process-ipc-inventory.test.ts`)**:
  - `src/main/clip-playback.test.ts`: 17/17 tests passed (first launch, quantized switch, cancel queued launch, scene Stop/Keep Playing, immediate bin Stop, live edit/undo/redo, error isolation, stale/reset fencing).
  - `src/main/ipc/main-process-ipc-inventory.test.ts`: 7/7 tests passed.

## Build and run the checks

Use the repository's pinned pnpm, existing workspace dependencies, Chromium and stock Csound 7. Run from the repository root. The native build command stages the engine for this host. Choose the matching build directory for CTest, including `-C Release` on Windows.

```sh
pnpm --filter @blue/data build
pnpm --filter @blue/engine-client build
pnpm --filter @blue/app engine:prepare
pnpm --filter @blue/data test src/clips/clip-playback.test.ts
pnpm --filter @blue/engine-client test tests/protocol.test.ts tests/engine-client.test.ts tests/capabilities.test.ts
pnpm --filter @blue/app test src/main/clip-playback.test.ts src/main/engine-bridge.test.ts src/renderer/tests/audioclip-score-object-editor.test.tsx
pnpm --filter @blue/app run test:browser src/renderer/browser/clips-panel.browser.test.tsx
pnpm --filter @blue/engine-native test
ctest --test-dir native/blue-engine/build-darwin-arm64-release -C Release -R 'RuntimeScore(Reconciliation|Protocol|ClipsCsoundIntegration)Tests|EngineCapabilitiesTests' --output-on-failure
pnpm --filter @blue/app build:main
pnpm --filter @blue/app build:preload
pnpm --filter @blue/app build:renderer
pnpm test
pnpm lint
git diff --check
```

Build the stock integration executable if needed with `cmake --build native/blue-engine/build-darwin-arm64-release --config Release --target test_csound_integration`. For acoustic acceptance, run it with `--runtime-score-clips-only` and the required stock runtime installed. A skipped acoustic check provides no timing evidence. Use the [acoustic workflow](../../.github/workflows/audio-clip-correctness.yml) for Linux and Windows.

## US1 · Control a running performance

1. At 120 BPM make one-bar drums and four-bar bass on two root Tracks. Put a replacement on the drum Track in a second scene. Launch the first scene, then queue the replacement and choose Track Stop with Bar selected. The original drums stop at the next bar, the queued replacement disappears and bass stays in phase. Repeat with both Tracks addressing the same instrument and inspect the acoustic outputs.
2. Cancel the drum stop on each side of its boundary and repeat from a detached grid. Only a pre-boundary cancel retains the outgoing clip. Repeat Stop All. Once silent, wait two bars, relaunch and confirm the original clock grid. Transport Stop followed by first launch starts immediately. Repeat with None and a meter change. A direct bin Stop is immediate at every grid.
3. Delay first-launch preparation and then stop. Drain the queue and verify that no engine starts. With bass running, delay an intersecting multi-Track scene, queue a second launch behind it, and stop the target. Verify no superseded launch becomes audible, unrelated accepted work is preserved, and all temporary media leases are released.

## US2 · See an audible performance

1. Exercise Trigger from Start, Legato from Clip and Legato from Project with different-length loops. At 44.1 and 48 kHz, compare a marked recording or deterministic note-on sequence with the reported frame. At that frame both grid and bin-editor mapping agree within one 64-frame control block. Verify mid-phrase starts and a one-shot end.
2. Edit loop length or source while playing, then undo and redo. Observe the original pass until its wrap. Check Original, Sync, Re-Pitch, reverse, a bounded excerpt, and a legacy full-file loop/EOF. Move the edit cursor and zoom while watching the playback head. A relink to a different displayed recording hides the old head.
3. Launch two scenes with Keep Playing on one Track. Check one, mixed contributing rows and silence. Include a same-bin retrigger, an empty active loop and a pending stop. Compare docked and floated views, keyboard-accessible state text and reconnect behavior. Delay/reorder status, hide the window and switch projects. No stale head, scene or command may carry over.

## US3 · Inspect a bin or scene

Inspect a PianoRoll, numeric GenericScore, linked Instance, unsupported generator, missing AudioClip and the same clip after relinking. Test an assignment with an enabled numeric fallback and one with no valid target. Inspect a mixed eligible/ineligible scene while another scene plays. A known blocker names the target, reason and remedy. A deferred dependency explains the outstanding check. Final scene rejection leaves the current performance alone. Prove inspection reads only selected media and never compiles, plays or runs project scripts.

## Compatibility and acceptance

Open a legacy project with Blue Live and a project with standalone Clips. Run the current app with a v5-only engine, then an older v5 client with the new engine. Check original launch/stop, fallback membership, scoped controls with the new app, and an explanation where timing is unavailable. Compare serialized project, clean/dirty flag and history count before and after transient operations. A real authored edit must still commit, undo and redo. Use fake scheduler ticks to check poll/animation counts under 128 instances. Record any timed reference-machine results separately using the [performance guide](../../docs/performance-testing.md).

## Verification Results (T035)

- **Tested revision**: `68851bef494daa446370b0200b28976e072a158d` (`codex/clip-launcher`, working tree implementing Spec 127)
- **Host & runtime**: macOS 27.0.1 (`Darwin 27.0.0`, arm64); Stock Csound 7.0 (double samples, Dec 5 2026, commit `1a2665f95a96996a24049d18a6bc7e8a24914693`); staged enhanced `blue-engine` (`runtime-score-clips-feedback-v1`, `runtime-score-clips-v5`, `runtime-score-v6`).
- **Platform matrix coverage**:
  - **macOS (`darwin-arm64`)**: Executed locally (unit, browser, builds, lint, typography audit, staged native + stock Csound 7 acoustic integration at 44,100 Hz and 48,000 Hz).
  - **Windows (`win32-x64`) & Linux (`linux-x64`)**: Native C++/Csound acoustic and compatibility runs are deferred to CI via [`.github/workflows/audio-clip-correctness.yml`](../../.github/workflows/audio-clip-correctness.yml).

### Native & acoustic checks (44,100 Hz and 48,000 Hz)

- `pnpm --filter @blue/app engine:prepare` built and staged the Release engine using `/Library/Frameworks/CsoundLib64.framework/Headers`. The staged binary's `--probe-csound --json` reported `runtimeScoreHost: "available"`.
- `BLUE_REQUIRE_CSOUND_AUDIO_TESTS=1 pnpm --filter @blue/app test src/main/clip-playback-sync.integration.test.ts` (unsandboxed for stock Csound 7 access): `1` file, `6/6` tests passed (`16.75 s`), verifying 44,100 Hz and 48,000 Hz real staged `blue-engine` + stock Csound sync across `triggerFromStart`, `legatoFromClip`, `legatoFromProject`, 1-bar/4-bar loops, mid-loop edit wrap, source-rate conversion, and `prepared-excerpt` within `<= 64` frames.
- Native checks reported by `native-dev` (swarm `#78`, `macOS arm64`):
  - `ctest --test-dir native/blue-engine/build-darwin-arm64-release -C Release -R 'RuntimeScore(Reconciliation|Protocol|ClipsCsoundIntegration)Tests|EngineCapabilitiesTests' --output-on-failure` (sandboxed): `3` passed (`EngineCapabilitiesTests`, `RuntimeScoreReconciliationTests`, `RuntimeScoreProtocolTests`), `1` skipped inside sandbox (`RuntimeScoreClipsCsoundIntegrationTests`).
  - `native/blue-engine/build-darwin-arm64-release/tests/cpp/test_csound_integration --runtime-score-clips-only` (unsandboxed): exit `0` across 44,100 Hz and 48,000 Hz (`checkTwoTrackSharedInstrumentStopAndRelaunch`, `checkClipsFeedbackAcousticAgreement`).
  - `pnpm --filter @blue/engine-native test` (unsandboxed): `39/39` script tests (`scripts/*.test.mjs`) and `18/18` CTest unit suites (`build-darwin-arm64-debug`).

### Builds, workspace tests, browser, compatibility, and lint

- `pnpm --filter @blue/data docs:api && pnpm --filter @blue/data build && pnpm --filter @blue/engine-client build`: exit `0`.
- `pnpm --filter @blue/app build:main && pnpm --filter @blue/app build:preload && pnpm --filter @blue/app build:renderer`: exit `0`.
- `pnpm --filter @blue/app run test:browser src/renderer/browser/clips-panel.browser.test.tsx` (unsandboxed for localhost Playwright server): `1` file, `69/69` tests passed (`25.84 s`), covering docked and detached windows, enhanced `feedback-v1` + `v5-fallback`, scoped controls, eligibility examples, single-rAF/visibility/staleness, and fake-clock bounds.
- `pnpm test` (unsandboxed so `@blue/java-runtime` `~/.m2`, stock Csound 7, and loopback `127.0.0.1`/UDP tests run): exit `0` across all 7 workspace projects and `pnpm test:scripts` (`160 passed, 1 skipped (161)` Windows-only `spawnNpm` test on macOS); `@blue/engine-client` `4/4` files (`107/107`), `@blue/app` `585 passed | 1 skipped (586)` files (`7288 passed | 24 skipped (7312)` tests). Inside the sandbox, `@blue/data` passed `238 passed | 4 skipped (242)` files (`3566 passed | 65 skipped (3631)` tests; Csound integration suites skipped without network/system framework access).
- `pnpm lint`: passed (`6/6` workspace lint, format, native lint, Java Maven `validate`, and typography checks).
- `pnpm audit:renderer-typography`: passed (`"passed": true`, `0` findings, `0` stale exceptions).
- `git diff --check`: clean.

### Follow-up regressions (T036–T042)

- The seven focused app suites passed 192 tests on macOS arm64. They cover malformed eligibility results, changed stop grid and meter behind a blocked publication, cancellation scope and lease release, native reads with a repeated frame, a suspended waveform, legacy source bounds, Save As during a real file header read, and IPC startup registration and request ownership.
- Five focused Chrome regressions passed. They exercise delayed grid gestures in docked and detached windows, shared native timing age and phase, and independent eligibility requests that share one renderer sender.
- `BLUE_REQUIRE_CSOUND_AUDIO_TESTS=1 pnpm --filter @blue/app test src/main/clip-playback-sync.integration.test.ts -t 'matches the prepared legacy reader'` passed with the staged macOS arm64 enhanced engine and stock Csound 7. The 44,101-frame stereo source at 44.1 kHz produced a 48,001-frame derivative at 48 kHz. Rendered audio confirmed the reverse last frame, the 12,000-frame seek, wrap at the verified derivative length, and silence past EOF.
- Main and preload builds, renderer type checking, and workspace lint passed.

### Desktop compatibility and editing (T043)

On December 6, 2026, the macOS arm64 Electron desktop opened a disposable saved project at 48 kHz, 120 BPM and 64 frames per control block. The project contained a one-bar AudioClip, a four-bar bass phrase, a replacement and a missing recording. The audio driver was Csound’s null driver. Acoustic checks used recorded samples separately.

| App and engine | Observed result |
| --- | --- |
| Feature 127 desktop with the enhanced engine | The docked grid and floated grid showed queued, stopping, mixed and silent states. Keyboard Track Stop cancelled the incoming clip. Cancelling the pending stop retained the outgoing clip. Stop All preserved the same performance through two silent bars and a quantized relaunch. Transport Stop released it. The AudioClip showed a waveform playhead. |
| Feature 127 desktop with the v5 engine built from `68851bef494daa446370b0200b28976e072a158d` using the stock Csound 7 SDK | The same keyboard sequence, cancellation, mixed membership, two silent bars and relaunch passed in the docked and floated views. The desktop reported v5 fallback and left the waveform head hidden. Engine SHA-256 `c769c73ef06882a11c2e72c084cbcd9873160e17d7e1fc1d413db92f45e0b928`. |
| Previous packaged desktop with the enhanced engine | The original desktop launched the scene, switched the drum clip on the grid and stopped the replacement while bass continued. The old app came directly from the [PR package build](https://github.com/kunstmusik/blue/actions/runs/47601602879), macOS artifact `15967746705`. The verified enhanced engine SHA-256 was `74357ea403645c1f69c58a94b5d8a72ac7d9c7bdb7c103d3d3376590167aa2e7`. |

The three combinations retained identical saved XML, the original history and saved-state IDs, document revision zero and zero undo entries. In a separate floated AudioClip editor, shortening a sounding two-second excerpt to one second, undoing and redoing produced 96,000 → 48,000 → 96,000 → 48,000-frame cycles on the same performance. The edit added one history entry, Undo restored the saved state, and stopping playback cleared the waveform head.

The previous macOS package also supplied a negative case. Its own bundled v5 engine (`7c4c6fbc613d9117b994518b20d34e7b9e05527f12544746f58d2dc29d02d675`) advertised the v5 protocol but reported `runtimeScoreHost: "unsupported-mode"` in its runtime probe. The initial 127 desktop attempted to compile a clip with it and Csound reported an unknown `blueClipVoice` opcode. With the startup fix, the same desktop operation identified the missing voice host and offered an engine update or a compatible engine in Realtime Render Settings. The performance stayed idle and the saved state and history were preserved.

For T045, a synthetic stereo WAVE_FORMAT_EXTENSIBLE file containing 16-bit PCM reproduced the discrepancy between inspection and launch. Stock Csound rendered 48,000 frames per channel at 48 kHz, with nonzero RMS on both channels. The regression checks the full-file streaming reader as well as the stricter bounded and prepared readers. T046 verifies that missing or unreadable media identifies the affected bin without disclosing an absolute recording path.
