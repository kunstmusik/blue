# Validate shared Score and Clips playback

**Release target** Blue 3.0.0. These scenarios are the acceptance procedure for Spec 129. The shared feature and its new test files are planned. Existing baseline commands can be run now.

## Prerequisites and baseline

Use the clip-launcher checkout, the workspace pnpm version, C++ build tools and a supported stock double Csound 7 runtime/SDK. Use the repository's platform setup with its declared opcode path. Start from the repository root. The stock-Csound workflow supplies these prerequisites on the three desktop targets. The physical output tests need a configured device on each reference machine. [Build and test environment](../../.github/workflows/audio-clip-correctness.yml) · [Release packaging](../../docs/release-guide.md)

```sh
pnpm install --frozen-lockfile
pnpm --filter @blue/data build
pnpm --filter @blue/engine-client build
pnpm --filter @blue/engine-native build
pnpm --filter @blue/data test src/score/audio/audio-clip-stretch.integration.test.ts
pnpm --filter @blue/app test src/main/clip-playback-sync.integration.test.ts
pnpm --filter @blue/engine-native test:integration
```

Set `BLUE_REQUIRE_CSOUND_AUDIO_TESTS=1` for the required stock-Csound suites, using the shell's environment syntax. A skipped runtime case does not establish acceptance. The checkout already has the Score/Clips suites above. The new commands below become runnable as their tasks land.

```sh
pnpm --filter @blue/engine-client test
pnpm --filter @blue/app test src/main/project-audio-coordinator.test.ts
pnpm --filter @blue/app test src/main/shared-playback-parity.integration.test.ts
pnpm --filter @blue/app test:browser src/renderer/browser/shared-playback.browser.test.tsx
pnpm --filter @blue/app build:main
pnpm test
pnpm lint
```

Use the existing test fixtures for source generation and collect the actual native master for the new tests. During release acceptance invoke the new shared case directly with stock Csound required, as in the acoustic workflow. A local mock, null output or older standalone launch cannot substitute for the physical runs below.

## 1. One handoff, two real engine lifetimes

1. Build or open the deterministic reference project. It has a fixed 120 BPM four-four Score, drums and bass with onsets on bars 5 and 7, another Track using the same instrument target, a shared automated reverb, an eight-bar stereo stem and a two-bar bass fill. For the independent US1 synth comparison use the fixture variant without the stem. Enable the stem for US2 and the full release workload. Set 1 Bar launch quantization, `ksmps=64` and matched effective profiles. Include two seconds of capture after the arrangement.
2. Select **Render on Play**. Open the project and verify the device is free while editing. Start Score, queue the fill on Bass during bar 4, then queue Return to Score during bar 6. Bass changes once on each prescribed downbeat. Drums, the playhead, unaffected voices and the existing reverb continue. The extra Track and its note-off continue on the same instrument. Stop transport. Verify the device is released after the final use.
3. Select **Always On** and enable project audio. Observe the graph ready with Score stopped. Run again on that same open graph. Repeat with reproducible prior input and an existing reverb tail. Stop transport, check the parked mixer, then use Audio Off and verify release. There is exactly one output owner in each performance and no new project history or dirty flag.
4. Run both digital masters against their independently generated Disk CSDs. Check equal frame counts and every channel through its last tail. Alter one reference sample or suppress a downbeat to verify that the comparison fails. Keep the ordinary, unmodified Score render as an additional control. [Reference details](contracts/parity.md)

## 2. Recover a stem in progress

Overlay a file-backed Track with the fill, then return in the middle of the stem's long fade. Do this in both modes for Original, Sync and Re-Pitch with identifiable source pulses. Also cover reverse/non-unity pitch, mono/stereo, channel changes, cross-sample-rate source, Unicode filenames, cropped range and export with only original media present. A second reader of the same file continues. The resumed sample, fade phase, channel routing and duration match disk. An ordinary synth note crossed mid-span waits for its next authored onset.

## 3. Clips first, scene, stops and Return All

In both modes, launch a Clip from rest. Other Tracks are quiet. Join Score at the current beat. Launch the Clip/Stop/Keep Playing test scene, cancel a queued change from a detached panel, and use Return All with quantization enabled and with None. Verify one effective boundary for each surviving group. Test a missing file before the boundary, a pending change at wrap, an explicit seek and a Score ending while Clips run. Stop All Clips leaves Score-following Tracks and the clock running. Transport Stop ends the performance. Send a late launch/cancel from the preceding transport run after Stop→Play on the same warm graph and revision. Delay audio preparation across an already reserved bar line. Neither can switch a Track in the wrong run or on the following bar. A late response from a replaced project changes neither panel.

## 4. Slow work, fallback and project history

- Open a legacy Score and a zero-Track Blue Live Set. Use the established F9 and Blue Live controls. Exercise old sidecar, unavailable output and unsupported orchestra/profile while a source sounds. The rejected shared operation gives a reason and preserves the healthy performance. A terminal device failure gives a recovery action.
- While cold, edit and Undo. Cancel a deliberately delayed preparation, switch projects and close the detached panel. Verify the abandoned document never starts. Save, Save As, relaunch and reopen to check app default, separate saved-project override, stale settings writers and clean normalized XML.
- While Bass is overridden, edit the written phrase and commit, undo and redo. Score stays silent on Bass until Return. Queue Return, then make one more edit or Undo before the bar. Return uses the latest ready accepted revision at the original crossing, or visibly rejects if that revision is unready. Delete the playing Clip and undo. The bin is restored for a future launch and no old gesture fires.
- With project audio off, use **Render to Disk and Play** (Shift+F9) on a project whose DSP exceeds realtime, or a deterministic deliberately paced equivalent for CI. Verify requested duration, whole-project versus selected range and tail in the completed file, which plays at normal speed. Repeat with an idle resident graph. Compare the ordinary generated CSD with the existing control. Keep a real heavy offline example in manual acceptance.

## 5. Release evidence

Run the packaged application on macOS arm64, Windows x64 and Linux x64 with the actual device, both rates and lifetimes. Take a master capture and applied-action record for each. Exercise cold preparation, warm reuse and simultaneous reader entry. Run the reference workload and counts, record physical period, p99/max, xruns and continuity, and compare the standalone CSD according to the [device contract](contracts/parity.md#reference-device-run). Use `pnpm --filter @blue/app test:performance:engine` on each controlled machine as extended by the implementation tasks. Attach raw results, device/backend and build identifiers to the acceptance record. Missing device evidence leaves the corresponding release qualification open.
