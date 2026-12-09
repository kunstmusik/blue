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
pnpm --filter @blue/app exec tsc -p tsconfig.host-tests.json
pnpm build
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

Select a PianoRoll, numeric GenericScore, linked Instance, unsupported generator, missing AudioClip and the same clip after relinking. Confirm selection and editing produce no checks or diagnostic banners. Choose **Check Playback** to inspect each in **Output → Project Messages**. Test an assignment with an enabled numeric fallback and one with no valid target. Inspect a mixed eligible/ineligible scene while another scene plays. A known blocker names the target, reason and remedy. A deferred dependency explains the outstanding check. Final scene rejection leaves the current performance alone. Prove inspection reads only selected media and never compiles, plays or runs project scripts.

## Compatibility and acceptance

Open a legacy project with Blue Live and a project with standalone Clips. Run the current app with a v5-only engine, then an older v5 client with the new engine. Check original launch/stop, fallback membership and scoped controls. Confirm missing timing leaves the grid in place and use **Check Playback** to see the playback-position explanation. Compare serialized project, clean/dirty flag and history count before and after transient operations. A real authored edit must still commit, undo and redo. Use fake scheduler ticks to check poll/animation counts under 128 instances. Record any timed reference-machine results separately using the [performance guide](../../docs/performance-testing.md).

## Initial implementation checks (T035)

- **Tested revision**: `68851bef494daa446370b0200b28976e072a158d` (`codex/clip-launcher`, working tree implementing Spec 127)
- **Host & runtime**: macOS 27.0.1 (`Darwin 27.0.0`, arm64); Stock Csound 7.0 (double samples, Dec 5 2026, commit `1a2665f95a96996a24049d18a6bc7e8a24914693`); staged enhanced `blue-engine` (`runtime-score-clips-feedback-v1`, `runtime-score-clips-v5`, `runtime-score-v6`).
- **Platform matrix coverage**:
  - **macOS (`darwin-arm64`)**: Executed locally (unit, browser, builds, lint, typography audit, staged native + stock Csound 7 acoustic integration at 44,100 Hz and 48,000 Hz).
  - Windows and Linux qualification ran separately in the [stock Csound workflow](../../.github/workflows/audio-clip-correctness.yml).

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

On December 6, 2026, the macOS arm64 Electron desktop opened a disposable saved project at 48 kHz, 120 BPM and 64 frames per control block. The project contained a one-bar AudioClip, a four-bar bass phrase, a replacement and a missing recording. The audio driver was Csound’s null driver. Acoustic checks used recorded samples separately. The final desktop, engine, edit/undo and legacy-project checks were repeated at `1145da2bcd4ebde41216f935209be5611f3ae33b`.

| App and engine | Observed result |
| --- | --- |
| Feature 127 desktop with the enhanced engine | The docked grid and floated grid showed queued, stopping, mixed and silent states. Keyboard Track Stop cancelled the incoming clip. Cancelling the pending stop retained the outgoing clip. Stop All preserved the same performance through two silent bars and a quantized relaunch. Transport Stop released it. The AudioClip showed a waveform playhead. |
| Feature 127 desktop with the v5 engine built from `68851bef494daa446370b0200b28976e072a158d` using the stock Csound 7 SDK | The same keyboard sequence, cancellation, mixed membership, two silent bars and relaunch passed in the docked and floated views. The desktop reported v5 fallback and left the waveform head hidden. Engine SHA-256 `c769c73ef06882a11c2e72c084cbcd9873160e17d7e1fc1d413db92f45e0b928`. |
| Previous packaged desktop with the enhanced engine | The original desktop launched the scene, switched the drum clip on the grid and stopped the replacement while bass continued. The old app came directly from the [PR package build](https://github.com/kunstmusik/blue/actions/runs/47601602879), macOS artifact `15967746705`. The final enhanced engine SHA-256 was `ef7f50b5e59b4fa4ee37563abd26335c7275256e09f9f939a79862712aeaac20`. |

The three combinations retained identical saved XML, the original history and saved-state IDs, document revision zero and zero undo entries. In a separate floated AudioClip editor, shortening a sounding two-second excerpt to one second, undoing and redoing produced 96,000 → 48,000 → 96,000 → 48,000-frame cycles on the same performance. The edit added one history entry, Undo restored the saved state, and stopping playback cleared the waveform head.

The built desktop also reopened the shipped Blue 2.1.0 beta project. Its Clips panel offered to add a root Track, Blue Live retained the GenericScore in its Live Space, and returning to Score preserved the saved XML, clean state and empty history. [Legacy project fixture](../../examples/features/blueLiveMidi.blue)

The previous macOS package also supplied a negative case. Its own bundled v5 engine (`7c4c6fbc613d9117b994518b20d34e7b9e05527f12544746f58d2dc29d02d675`) advertised the v5 protocol but reported `runtimeScoreHost: "unsupported-mode"` in its runtime probe. The initial 127 desktop attempted to compile a clip with it and Csound reported an unknown `blueClipVoice` opcode. With the startup fix, the same desktop operation identified the missing voice host and offered an engine update or a compatible engine in Realtime Render Settings. The performance stayed idle and the saved state and history were preserved.

For T045, a synthetic stereo WAVE_FORMAT_EXTENSIBLE file containing 16-bit PCM reproduced the discrepancy between inspection and launch. Stock Csound rendered 48,000 frames per channel at 48 kHz, with nonzero RMS on both channels. The regression checks the full-file streaming reader as well as the stricter bounded and prepared readers. T046 verifies that missing or unreadable media identifies the affected bin without disclosing an absolute recording path.

### Hosted stock Csound qualification (T035, T043)

On December 6, 2026, the three runners used stock Csound 7.0.0 with double-precision samples at revision `1145da2bcd4ebde41216f935209be5611f3ae33b` of Blue. Each ran all seven clip synchronization tests, all 14 preparation tests and the native Clips acoustic executable. The tests compared the reported phase and source playhead to audio markers for all three launch modes at 44,100 and 48,000 Hz. [Acoustic workflow run](https://github.com/kunstmusik/blue/actions/runs/47666119008)

| Target | Largest measured onset delay at 44.1 / 48 kHz | Synthetic capture |
| --- | --- | --- |
| [macOS arm64](https://github.com/kunstmusik/blue/actions/runs/47666119008/job/146134443999) | 62 / 32 frames | [macOS capture](https://github.com/kunstmusik/blue/actions/runs/47666119008/artifacts/15993754689) |
| [Windows x64](https://github.com/kunstmusik/blue/actions/runs/47666119008/job/146134444243) | 62 / 32 frames | [Windows capture](https://github.com/kunstmusik/blue/actions/runs/47666119008/artifacts/15995410359) |
| [Linux x64](https://github.com/kunstmusik/blue/actions/runs/47666119008/job/146134444230) | 62 / 32 frames | [Linux capture](https://github.com/kunstmusik/blue/actions/runs/47666119008/artifacts/15995175510) |

The onset figures cover 48 wraps on one Track and 32 on the other at each rate. Every measurement fell within the 64-frame control block. The separate CLI export suite skipped its two POSIX path cases on Windows. All launcher acoustic cases ran on all three platforms.

### BlueX7 render reference (T048)

Installing the stock Csound SDK in the distribution builds also enabled the existing BlueX7 reference render in those jobs. All three produced 751,872 mono samples at 44.1 kHz. The test retains the four previously accepted exact hashes. For a new hash it checks the entire waveform against the accepted reference on a signed 2⁻²⁹ full-scale grid. A match bounds the deviation of every sample to less than 1.87 × 10⁻⁹ full scale.

| Stock Csound 7.0.0 build | Exact SHA-256 of the PCM samples |
| --- | --- |
| [macOS arm64](https://github.com/kunstmusik/blue/actions/runs/47666118971/job/146134489478) | `5e427ac6372313a15a313b65f21be6303f025df5b681a4ad92d769fe53935f31` |
| [Windows x64](https://github.com/kunstmusik/blue/actions/runs/47666118971/job/146134489119) | `75f682d4e2e0e73f575360a45605c368baa65e02ba931c761c55d5466bd387c2` |
| [Linux x64](https://github.com/kunstmusik/blue/actions/runs/47666118971/job/146134489662) | `588c9ce094415a218897c5c8fb657e5e8d6392c7071d8fc2b676229fb4d0a093` |

An independent render of the same orchestra and score with the Linux release produced the hosted Linux hash. Comparing its double-precision samples directly to the accepted macOS PCM gave a maximum absolute difference of 1.185 × 10⁻¹³ and an RMS difference of 1.211 × 10⁻¹⁴ full scale. All three hosted waveforms matched the fixed-point reference. A single-sample perturbation of 2⁻²² full scale failed the regression.

### Ordinary Score tempo compatibility (T049)

The stock Csound 7.0.0 CLI returned an error when one score section supplied two tempo statements, including two identical 120 BPM statements. It still wrote a WAV. This reproduced the package test failures on all three platforms and explained why those WAVs could not serve as timing references.

At `02b065cad`, Blue's ordinary realtime Score builder emits the single authored numeric tempo table for this case. In an independent Linux render at 48 kHz, the first note at beat 2 began at frame 48,001 for both constant-tempo cases and at frame 84,033 for the authored 60→120 BPM ramp. All three renders exited successfully. The stored project and archival CSD retained their original data. The 13 tempo cases also passed with the pinned macOS 7.0.0 library and with the later installed Csound 7 build. The acoustic comparison still uses a 64-frame bound for every case admitted to Runtime Score. [Playback contract](../124-runtime-score-scheduling/contracts/playback-lifecycle.md)

### Windows WAV render (T050)

The stock Windows Csound 7.0.0 CLI rejected `-o stdout` before the first note. Blue now passes the authorized staging descriptor to Csound's soundfile encoder and sends teardown messages to stderr. In a separate Wine run with the DLL extracted from the pinned Windows installer, the production render wrote 4,416 stereo frames at 44.1 kHz in both sample formats. PCM16 measured 17,708 bytes with a 0.300018 peak. Float32 measured 35,416 bytes with a 0.300000 peak. Both files ended at the exact length declared by their RIFF headers.

The native Windows runner passed the existing publication checks and the strengthened sine test, which verifies stereo PCM16, 44.1 kHz, the 0.3 peak and the exact RIFF length. [Windows distribution run](https://github.com/kunstmusik/blue/actions/runs/47666118971/job/146134489119)

## Distribution qualification

All three distribution jobs passed at Blue revision `1145da2bcd4ebde41216f935209be5611f3ae33b`. Each job verified that the staged executable reported an available Runtime Score voice host, ran the workspace tests and lint, built its installer and launched the packaged app. Linux also ran the direct and extracted AppImage. [Distribution workflow](https://github.com/kunstmusik/blue/actions/runs/47666118971)

| Target | Application tests passed / skipped | Installers |
| --- | --- | --- |
| [macOS arm64](https://github.com/kunstmusik/blue/actions/runs/47666118971/job/146134489478) | 7,313 / 25 | [DMG](https://github.com/kunstmusik/blue/actions/runs/47666118971/artifacts/15995182708) |
| [Windows x64](https://github.com/kunstmusik/blue/actions/runs/47666118971/job/146134489119) | 7,287 / 51 | [Windows installer](https://github.com/kunstmusik/blue/actions/runs/47666118971/artifacts/15995238544) |
| [Linux x64](https://github.com/kunstmusik/blue/actions/runs/47666118971/job/146134489662) | 7,308 / 30 | [AppImage](https://github.com/kunstmusik/blue/actions/runs/47666118971/artifacts/15995591185) · [Debian package](https://github.com/kunstmusik/blue/actions/runs/47666118971/artifacts/15995157280) |

On the macOS desktop, the full workspace build passed all 25 tasks. Workspace tests and lint passed, including 7,314 application tests, 3,635 data tests and 107 engine-client tests. The local application and data suites reported 24 and six skips respectively. All four focused native Release suites ran with Csound available.
