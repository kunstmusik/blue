# Validate dynamic Orchestra CRUD

Run from the clip-launcher worktree root. Development and packaged builds
negotiate live Orchestra edits for compatible sessions. The
[stable 3.0.0 checklist](../../docs/desktop-audio-qualification.md)
tracks physical device and native desktop qualification.

## Implementation closeout

The 2026-12-12 listening review concluded after the Orchestra and Clips walkthrough.
Two fixes from that review are covered by regression tests.

- `7a22ede35` keeps long effect chains scrollable inside the [Mixer strip](../../packages/blue-app/src/renderer/browser/live-mixer-history.browser.test.tsx) without moving the dock.
- `162bf1e8e` reports a missing or disabled instrument for the [current launch](../../packages/blue-app/src/renderer/browser/clips-panel.browser.test.tsx). In Electron with null audio, launching the Lead one-shot without instrument 3 showed one toast and left Score in control. Its Track tooltip preserved `p1 = 3.125`. With instrument 3 present, the clip took over without an error. The Clips and shared playback browser suites passed 109 cases, including detached scene launches and superseded requests.

The workspace tests, lint, data build and API docs, app main and renderer builds
and whitespace check passed. See [structural verification](#structural-verification)
for the playback matrix and independent render results.

On 2026-12-14, the macOS arm64 Release sidecar rebuilt from `add04245b`
passed all 42 native Release tests, including `MeteringBenchmarkSoak`,
with double-precision Csound 7.1.0 at `d0a1283ef`. This follows the earlier
benchmark failure recorded under [local validation limits](#local-validation-limits).
The 146 app cases included the live Orchestra workflow and independent
render comparisons with dummy audio. Hosted correctness passed at the
same Blue revision. [Audio correctness workflow](https://github.com/kunstmusik/blue/actions/runs/49209908991)

The [stable 3.0.0 checklist](../../docs/desktop-audio-qualification.md) tracks remaining native
desktop verification for SC-003, the physical matrix for SC-004 and
packaged capability, fallback and build checks on the final candidate.

Keep the raw CoreAudio recording when a PCM mismatch prevents generation
of `driver.json`. The verifier checks those raw samples first, records
the measured failure without callback statistics and still attempts the
independent stock replay. [CoreAudio capture procedure](../../docs/performance-testing.md#macos-coreaudio-capture)

Adding a subchannel, inserting a reverb and sending instruments to it during
playback exposed the [startup routing limit](../../docs/manual/mixer.qmd#effects-and-sends).
Spec 131 keeps instrument Apply and looping independent of pending routes.
Changing those routes in the running mixer is a separate feature.

## Baseline and build

Use [desktop prerequisites](../../README.md), stock double-precision Csound 7 with plugin headers, matching plugins and the [native staging checks](../../native/blue-engine/README.md#building). Use a disposable project and native paths on each host.

```sh
pnpm install --frozen-lockfile
pnpm build
pnpm --filter @blue/app engine:prepare
pnpm verify:native-workspace
pnpm --filter @blue/data test src/score/runtime-score.test.ts src/blue-data/shared-playback-reference.test.ts
pnpm --filter @blue/engine-client test
pnpm --filter @blue/engine-native test
pnpm --filter @blue/app test src/main/project-runtime-reconciliation.test.ts src/renderer/tests/orchestra-arrangement-actions.test.tsx
```

Record baseline commit, Csound probe and generated project CSD. Before implementation, verify the existing restart behavior and the absence of the new action. Reproduce rejected ID changes and inspect the channel association before changing it. Run the negative playback fixtures in the first implementation phase.

## Automated desktop check

After the build, run `pnpm --filter @blue/app verify:live-orchestra` for a
development run. Set `BLUE_ELECTRON_BINARY` to the absolute path of the
unpacked Blue executable to test a package. The [PR job](../../.github/workflows/pr.yml)
runs this check on macOS, Windows and Linux.

The [driver](../../packages/blue-app/scripts/verify-live-orchestra.mjs) creates
a temporary profile and project per mode and enables live Orchestra for the
child process. It uses the real engine with Csound's null output. It checks
that a bad draft preserves the accepted version, Apply reports the failure,
and the Score playhead wraps. It floats Orchestra, replaces the entire body
with a filtered oscillator, checks the saved code digest and applies by
shortcut. Disable, native menu Undo and Redo, and Enable must preserve the
original engine generation and playback run across another wrap.

## Listening walkthrough

Use a copy of the [device workload](../../docs/performance-testing.md#measure-edits-to-a-running-orchestra)
at your output rate. The audio correctness workflow also produces the
`live-orchestra-device-projects` artifact. Keep the original files intact
for measured trials. Start at low monitor volume.

1. Open `fixture.blue` and loop a selection with both instruments. Listen
   for regular drum pulses and a sustained lead. Check the loop seam before editing.
2. In Orchestra select **2 · Sustaining lead**. Paste `invalid.orc` into
   Instrument. The old lead should continue while typing and after clicking
   the refresh icon. Expect a single error toast with **Show Output**.
3. Float Orchestra. Replace the entire body with `apply.orc` and press
   **Cmd+Shift+Enter** on macOS or **Ctrl+Shift+Enter** elsewhere.
   Listen for a quieter, higher lead at the next attack. The previous
   release, drum pulse and playhead should continue through the change.
4. Disable the lead, Undo, Redo and enable it again. Check the next attack
   after each operation. Import `cold-instrument.xml` at ID 3 and launch
   **Play the cold instrument**. Check that its new note sounds.
5. Launch **Orchestra fill** and use **Return to Score**. Listen for a
   clean handoff at the current position. Repeat in **Render on Play** and
   **Always On**. Use the cases below for Track editors, routing and history.

## Exercise the shipping path after implementation

Run `pnpm --filter @blue/app dev` or launch the built desktop app. Test fallback with a peer lacking the live Orchestra capability or a session outside live editing admission. Use two root Tracks, fixed 120 BPM, 48 kHz stereo, ksmps 64, numeric Generic Instruments 1 and 2 and an audible delay on the lead. Give the lead a long finite note, short repeated attacks and a release. Use a quieter replacement with a clearly different pitch. Add a drum Clip and lead Clip. Save the baseline. Repeat in both engine modes, with Score alone, Clips alone and both. Repeat the direct-output cases without the mixer.

| Story | Procedure and expected result |
| --- | --- |
| US1 | Change the lead, type invalid text, save and launch the drums. The lead stays unchanged. Apply and inspect the failure. Correct and apply by shortcut during a long note. The next attacks change once while the old release and delay continue. Exercise A → B → C → D from the [editor contract](contracts/editors.md), including unrelated edits and an Undo racing preparation. |
| US2 | Import an eligible instrument absent at startup, place a later note, launch a Clip and inspect its dry Master route. Duplicate, edit and apply only the copy. Test blank Add, paste, enable and disabled draft. No device reopen, shared copies or accidental attacks. |
| US3 | With equal fractional note IDs across two versions, queue a scene, disable, remove, reuse the ID and release each note separately. Check group refusal and unaffected drums. Try conflicting and valid renumbers. Compare written events, strip association and dirty state before and after Undo/Redo. Test stale releases and exhaustion. |
| US4 | In a detached Track editor create, edit, replace and clear a Track instrument while a loop is running. Check the next eligible attack, a preserved explicit note and an AudioClip. Clear with valid and missing fallback. Launch and Return on the change boundary. Remove and recreate the Track and reject old requests. |

Open main and detached views together. Exercise keyboard-only use, IME, focus change, Save As, close and reopen, cancellation and project replacement. Confirm that Blue Live Evaluate still works in its own session. Test a Library editor, old engine, whole-score project, dependency-changing edit, sparse addresses and deliberately exhausted capacity. Confirm clear recovery and ordinary playback. Check paused and parked audio separately. Audio Off followed by a new start reads the project. A saved invalid body can fail normal startup.

## Regression and release checks

Select the staged executable for the current platform, for example in a POSIX shell on Apple silicon. Set the native Windows executable path via PowerShell on Windows.

```sh
export BLUE_ENGINE_PATH="$PWD/packages/blue-app/.engine-stage/blue-engine"
pnpm --filter @blue/data test
pnpm --filter @blue/data docs:api
pnpm --filter @blue/engine-client test
pnpm --filter @blue/engine-native test
pnpm --filter @blue/engine-native test:integration
BLUE_REQUIRE_LIVE_ORCHESTRA_TESTS=1 pnpm --filter @blue/app test src/main/live-orchestra-parity.integration.test.ts src/main/live-orchestra-workflow.integration.test.ts src/main/live-orchestra-history.test.ts --maxWorkers=1
pnpm --filter @blue/app test:browser src/renderer/browser/live-orchestra.browser.test.tsx src/renderer/browser/track-instrument-apply.browser.test.tsx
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

Require all expected native tests to run. Record counts and skips separately. Run the [parity matrix](contracts/parity.md) including negative controls in ordinary CI. Ensure no authored project XML or normal CSD differences from the baseline for unchanged inputs. Preserve any pre-existing benchmark failure in the report.

On controlled desktops use the [device harness](../../docs/performance-testing.md#measure-edits-to-a-running-orchestra) with a matching packaged build and the [acceptance protocol](contracts/parity.md). Retain all raw artifacts externally. Record here the revision, OS, device, profile, actual open rate/buffer, passes and evidence path, worst deadline, gaps, controller overhead, sample comparison and verdict. No combination is qualified yet.

## Implementation baseline, 2026-12-12

At `c230cb85c` on macOS arm64, the previously staged engine reported stock Csound 7.1.0 and an available shared host with no live Orchestra capability. Rebuild before acceptance because the staged revision preceded HEAD. The two baseline data suites passed 58 cases with 9 conditional skips, and the two app suites passed 106 cases. Existing edits follow restart classification and there is no explicit source Apply.

Reviewed the constitution, repository and package guidance, headers, package metadata and component notices. Original work only in Blue-authored MIT data, engine client and native code, GPL-3.0-or-later app and repository documentation. No new third-party material, Java translations or dependencies. Retain existing component notice scopes. The existing metering timing issue remains separate.

## T034 evidence, 2026-12-12

Tested on macOS arm64 with double-precision stock Csound 7.1.0, the locally staged Release sidecar and the null audio backend. Start the development app normally. Use the body tab of an eligible numbered Generic Instrument in the project Orchestra. Typing and Save affect the project. Choose **Apply to Audio** or press Cmd+Shift+Enter on macOS or Ctrl+Shift+Enter elsewhere. Only new notes switch to the accepted version. A fresh open or ordinary Disk render uses the project source.

| Check | Result |
| --- | --- |
| Staged playback | 12/12 exact stereo comparisons at 48 kHz and ksmps 64. Score, Clips and both together ran with direct output and with the mixer in both Render on Play and Always On. |
| Reference and negative controls | Compared the entire pre-device stream from frame zero against a relocated standalone stock CSD. Moving the edit late or assigning it to the wrong instrument produced a mismatch in every profile. The data tests separately shifted an edit by one block. |
| Draft isolation | Saved and rejected a broken body. In combined playback the test moved Score drums, launched a drum Clip and applied a corrected lead. A separate staged test muted and restored Master during a rejected draft. Existing history and mixer gate scenarios also passed in a default development session. |
| Reuse and history | A parked session completed 100 Apply → Undo → Redo cycles after rejection. History tests cover grouping, intervening edits, eviction, cancellation, missed replies, Stop and Undo on either side of the native claim. See [host probe results](research.md#stock-control-results) for compiler rejection and activation lifetime. |
| Editor | Four Chromium cases passed, including composition, failed flush, shortcuts, duplicate suppression, stale reads, Output, detached Orchestra, Library isolation and Blue Live. |
| Tooling | Workspace tests and lint passed. Main and preload builds, renderer and host type checks, data builds and strict API docs passed. Conditional suites require the appropriate engine or platform. |
| Native | All 37 other Debug CTest cases passed. The separate MeteringBenchmarkSoak failed its 72.56 μs overhead threshold in isolation. An independently compiled unchanged c230cb85c control failed the same check. This remains an open timing issue. |

The shared host retains an immutable startup template for subsequent Score and Clip preparation. Its accepted map assigns the current sound to each onset independently of any editor draft. The recorded Orchestra actions in the opt-in capture contain the accepted public ID, authored body and actual adoption frame and order. A bounded direct Score includes its last scheduler block. An explicitly stopped Clips run uses the manually closed capture endpoint after the recorded releases and tails.

This checkpoint covers existing eligible bodies only. A fractional Score instrument number that would lose precision at its private address keeps ordinary playback at startup. A replacement that would reorder surviving fractional voices is declined. Packaged device, deadline and cross-platform qualification remain open.

## Playback format checks

The [live Orchestra suite](../../packages/blue-app/src/main/live-orchestra-parity.integration.test.ts)
passed 62 cases on each of stock Csound 7.0 and 7.1 on macOS arm64 with
the Release engine and null audio backend. The 128-output tests compare the
pre-device stream against a single disk CSD at 12 kHz with `ksmps=24` in
both engine modes. They exercise a long `outch` statement with mixing disabled
and a long `blueMixerOut` with mixing enabled. Check all channels for exact
agreement and confirm the final output carries signal. The replacement reads
`sr`, `kr`, `ksmps`, `nchnls`, `nchnls_i`, `0dbfs` and `A4`. The native
`OrchestraOrderTests` case also exercises a sounding revision larger than
64 KiB and rejects writes through opcode outputs and loop counters.

These are correctness checks. Use the [device protocol](contracts/parity.md)
at 44.1 and 48 kHz to measure performance on the intended hardware.

## SoundObject layers and live playback

Run the workflow suite against the current staged engine with the development default.
It builds fresh 44.1 kHz stereo projects with `ksmps=16` and no Tracks.
The optional `BLUE_TEST_ORCHESTRA_PROJECT` points to a local four-second 44.1/16
project with a BSB at ID 1, optional Generic at ID 2 and no external media. The test
loads it read-only, renders a temporary Disk CSD and checks the first pass. It
also tests a separate in-memory copy with notes for both instruments, adding
the Generic only when ID 2 is unused.

```sh
pnpm --filter @blue/app engine:prepare
BLUE_ENGINE_PATH="$PWD/packages/blue-app/.engine-stage/blue-engine" pnpm --filter @blue/app test src/main/live-orchestra-workflow.integration.test.ts --maxWorkers=1
```

- Select a project Generic Instrument. **Apply to Audio** remains visible with audio off, an unsupported session, or no status yet. Hover the header refresh icon to see the shortcut. Edit the body, switch to Comments, apply and verify the new sound. Check one failed attempt produces a single toast with access to Output.
- Add a Generic as instrument 2 before opening audio. Use `asig = vco2(p5,p4)`, `asig = zdf_ladder(asig, 800, 0.5)`, `asig *= linen:a(1, 0, p3, .02)` and `blueMixerOut(asig, asig)` on separate lines. Include a note such as `i2 0 0.5 220 0.1` in GenericScore. Start a short loop without reloading the project. Change pitch and Apply. Verify the owner and run token stay fixed, the pass increments and the next onset changes. Compare complete passes against a single performed CSD including releases and delay memory. Exclude the final disk termination block from this still-running comparison.
- Keep the BSB fixed. Its public ID and checked self-events remain valid. A modulated always-on insert starts at the first musical block, even if the device was already running. Compare the first pass against the ordinary Disk CSD without preroll.
- Add a neutral Track and give it a GenericScore targeting the existing Orchestra. Verify silence before the edit, audio after the next onset and successful Undo and Redo. New embedded definitions, readers and non-neutral mixer strips require an audio reopen.
- Add a Global Score instrument event before starting. Confirm standard Csound playback remains available with a reason for the disabled action. Standard playback still restarts at a loop.

### Verification on 2026-12-12

The staged macOS arm64 Release engine and stock double-precision Csound 7.1.0
passed 37 Orchestra checks in isolation, including the optional local project cases. A concurrent workspace build previously caused the Render on Play check to time out at pass two. Both engine modes reached pass three with the original timeout in the isolated run. The
four-second local first pass matched all 176,400 stereo frames of its ordinary
Disk CSD. Before helper start was deferred, an insert advanced through parked
blocks and diverged at frame 710. The independent modulated-insert fixture now
also compares the local control clock. Both engine lifetimes kept the same
owner and run token through the loop and an explicit Generic source change.
An isolated Electron session also verified Add, edit, Play and Apply without
reloading the project. A separate session verified Cmd+Shift+Enter after
opening the saved instrument. Both reported the accepted version in the audio session snapshot.
In a copy with the ladder filter, an invalid cutoff identifier produced one
error toast. **Show Output** opened the matching Csound diagnostic. Applying a
corrected cutoff from Comments changed the accepted version during the loop.
The synthetic case also switched to `moogladder` with an array, a loop, a
conditional and division. Both a fixed Generic alongside a timed BSB and an
entirely fixed Generic arrangement stayed on the shared transport.

Six separate Score and Clips handoff, timeline and history checks passed.
The warm-input case uses a fixed voice for a directly injected public Csound
note, preserving the same authored body and reverb comparison.

Lint, main and preload builds, host and renderer type checks, eight editor
browser scenarios, API reference, offline manual and the full workspace suite
passed. The desktop app used the same Release executable as the native tests.
Check that the staged binary and the native distribution match after rebuilding.
These checks used null audio. Physical device deadlines and packaged release
qualification are still open.


## Structural verification

Local checks on 2026-12-12 used the macOS arm64 Release sidecar, stock double-precision Csound 7.1.0 and null audio. These checks use the new source and Track capability. Physical qualification remains open.

| Criterion | Evidence and limits |
| --- | --- |
| SC-001 | The [workflow tests](../../packages/blue-app/src/main/live-orchestra-workflow.integration.test.ts) exercised 100 Apply and Undo pairs in each of 24 combinations of playback source, rate, mixer and engine lifetime. They verified 200 accepted changes per run and uninterrupted transport. The stress fixture isolates percussion on the right channel. It checks every sample from the first block through the final observation against authored attacks, exact release times and the gain accepted at each onset. Removing the first sounding block fails the comparison. Staged checks also covered Add, withdrawal, Undo, late note failure, correction, Save As and Return to Score during pending routing. A Unicode instrument import and duplicate produced independent stereo amplitudes through Apply, Undo and Redo. |
| SC-002 | All 40 [independent render comparisons](../../packages/blue-app/src/main/live-orchestra-parity.integration.test.ts) passed at 44.1 and 48 kHz. They include removal with releases, Undo, Track installation and Clear during a running Clip, Return to Score and wrong-time and wrong-owner controls. The independent [stock tests](../../packages/blue-data/src/blue-data/shared-playback-reference.test.ts) include the wrong-release control. A missed attack following an initialization error invalidates the capture. |
| SC-003 | The [Orchestra](../../packages/blue-app/src/renderer/browser/live-orchestra.browser.test.tsx) and [detached Track](../../packages/blue-app/src/renderer/browser/track-instrument-apply.browser.test.tsx) browser suites passed 20 cases in Chrome. They include host changes, selection, simulated composition, pending patches and stale status after reset. The [automated desktop check](#automated-desktop-check) passed both modes on macOS arm64 in the development build and the unsigned unpacked app at `318f899a4`. The run used null audio and Playwright keyboard events. Physical keyboard and native IME checks remain open on all three target desktops. |
| SC-004 | The [device workload](../../docs/performance-testing.md#measure-edits-to-a-running-orchestra) prepared both rates. Seven synthetic CoreAudio converter cases passed, including alignment at 44.1 kHz and validation of long silent tails. All 12 profiles were inconclusive without bench traces. No device deadline, CPU or continuity claim follows from null audio. |

The [compatibility suite](../../packages/blue-app/src/main/shared-playback-compatibility.integration.test.ts) passed against a local protocol 2 sidecar from Blue revision `2e83c311` over TCP. It declined the shared session and played ordinary Score audio. The [CI workflow](../../.github/workflows/audio-clip-correctness.yml) pins this revision for Linux. Hosted results remain unverified.

### Local validation limits

The workspace tests, lint, full build, engine staging, native workspace checks,
host and renderer type checks, manual and API documentation passed. The final
workflow rerun passed 49 cases, with the additional Unicode import case run
separately. The native integration run passed 15 of 16 cases with no skips.
`MeteringBenchmarkSoak` exceeded its existing time budget during the suite
and again in isolation. The isolated run measured 121.913 µs overhead against
72.562 µs allowed. Keep that failure visible alongside the separate physical
qualification work. The tests used the local machine and no actual device
deadline was measured. No packaged desktop profile is qualified.
