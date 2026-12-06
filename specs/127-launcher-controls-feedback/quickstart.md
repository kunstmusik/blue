# Validating standalone launcher controls and feedback

These are acceptance steps for Feature 127 once implemented. Record the tested revision, OS, engine capability, sample rate and results here. The 3.1 media and waveform release fixes have separate evidence in [Spec 126](../126-audio-clip-tempo-sync/quickstart.md).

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
