# Validate shared Score and Clips playback

**Release target** Blue 3.0.0. These scenarios are the acceptance procedure
for Spec 129. Track the remaining stable release checks under
[physical audio qualification](../../docs/desktop-audio-qualification.md#physical-audio).

## Try a clip while Score is playing

Start Blue from the clip-launcher worktree with `pnpm --filter @blue/app dev` or open an installed build. Open `fixture.blue` and press the main transport
**Play** button. In Clips, click the play triangle in the **Fill** row under
**Bass**. Bass switches on the next bar while Drums follows Score. Click
**Return Bass to Score** to rejoin the arrangement at the current playhead.
SoundObject audition uses its own exclusive playback.

## Move playback with the time ruler

In each audio mode, play a Score with material past beat 4. Click beat 4 on
the main ruler, let the playhead advance, then click beat 4 again. Each
click moves the current playhead. Pause, click a different beat, and resume
from that beat. Drag a render range from beat 0 to beat 2, stop and play
that range. Click beat 4 before the range ends. The selection end clears
and playback continues from beat 4. For a Score that requires the complete
Csound performer, verify that the marker moves, playback continues and
Blue explains how to start there with Stop and Play.

The renderer gesture test verifies two seeks and one history entry for
two clicks on the same beat. Undo, Redo and a range drag add no seeks.
The compatibility and reader suites passed 57 cases each on Csound 7.0
and 7.1, including a real bounded run, repeated seeks with a delayed
status update, preserved engine ownership and full Score guidance.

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

Set `BLUE_ENGINE_PATH` to the absolute path of the newly built sidecar and
`BLUE_REQUIRE_SHARED_PLAYBACK_TESTS=1` for the real shared application test.
Set `CSOUND_LIBRARY_PATH` to the library used by the `csound` command on `PATH`
when selecting another stock build. The managed playback child inherits the
verified library path from its engine probe.
The test configures the null backend and exercises a real bar-5 launch and
bar-7 Return in Render on Play and Always On. Set `BLUE_COMPARE_SHARED_PCM=1`
to require the native master and the independent stock replay to match through
the last sample. The strict comparison remains an acceptance gate. If a
sandbox denies POSIX shared memory, repeat verification with native IPC
available or use `BLUE_ENGINE_DISABLE_SHARED_MEMORY=1` for a diagnostic run.
`BLUE_COMPARE_SHARED_STEM=1` adds the Original 44.1 kHz stereo stem in the
48 kHz project. `BLUE_COMPARE_SHARED_PROCESSED=1` adds reverse/cropped Sync
with transposition and detune, and reverse/cropped Re-Pitch. Each file-backed
case uses the mixed Scene to stop the stem, then Return All to reopen the
original stem phase in its fade. The replay starts in a fresh directory
containing only the authored source after the sidecar and private worker
files have closed. Add `BLUE_CHECK_SHARED_PLAYBACK_44100=1` to the strict
synth and Original run to use a 44.1 kHz project and a same-rate original stem.
Set `BLUE_SHARED_TEST_CAPTURE_ROOT` to retain synthetic
captures, receipt JSON, and the stock CSD/WAV for inspection.

Set `BLUE_COMPARE_SHARED_TIMELINE=1` with `BLUE_COMPARE_SHARED_PCM` unset to
replay a performed launch, Seek, Score wrap, accepted Bass edit and Return in
one stock CSD. The reference keeps the nominal loop crossing as well as its
effective control block. Add `BLUE_COMPARE_SHARED_STEM=1` to include two
independent readers of the original file, or `BLUE_COMPARE_SHARED_PROCESSED=1`
for reversed Sync and Re-Pitch. The local synth, Original, Sync and Re-Pitch
masters matched every sample through the final automation and tail in both lifetimes.

To run command and history coverage, unset `BLUE_COMPARE_SHARED_PCM` and
select `BLUE_CHECK_SHARED_PLAYBACK_TRANSPORT=1`,
`BLUE_CHECK_SHARED_PLAYBACK_LATE_MEDIA=1`, or
`BLUE_CHECK_SHARED_PLAYBACK_HISTORY=1`. Add
`BLUE_CHECK_SHARED_PLAYBACK_CLIP_READER=1` for a late-entry Re-Pitch Clip
while an unaffected Score Track continues reading the same source file.
`BLUE_CHECK_SHARED_PLAYBACK_IMMEDIATE=1` runs a rolling **None** launch and
checks that an older Track request or preparation cannot replace a newer one.
Add `BLUE_CHECK_SHARED_PLAYBACK_RETIREMENT=1` to retrigger past the negotiated
Clip capacity and verify that a warm Stop clears the retired bindings.
Combining those selectors runs
independent fixtures for each operation. To run the compatibility suite,
set both `BLUE_REQUIRE_LEGACY_ENGINE_TESTS=1` and `BLUE_OLD_ENGINE_PATH`
to a prior sidecar and run
`pnpm --filter @blue/app test src/main/shared-playback-compatibility.integration.test.ts`.

Use the existing test fixtures for source generation and collect the actual native master for the new tests. During release acceptance invoke the new shared case directly with stock Csound required, as in the acoustic workflow. A local mock, null output or older standalone launch cannot substitute for the physical runs below.

### Factory example generators

The [December 10 playback report](example-playback-verification.md) records both 67-project inventories.
Ten projects in each inventory have since been restored to their earlier versions.
The restored Common Music projects use legacy Lisp commands. Two Brian Wong pieces use a label
reserved in Csound 7.1, four Dave Seidel pieces have a missing GEN09 separator, and
`mikelsonPmask.blue` references an absent instrument. Preserve these files when testing.
Record any failures against the actual inputs and keep adaptations in separate test fixtures.

To reproduce the historical comparison, use the example trees from `be716dd8c` in a separate checkout. Put `cmask`, `ngen`, and
`sbcl` on `PATH`. The AthenaCL examples use the `python` executable and need Python 3.12 or earlier
because this AthenaCL version still imports `sndhdr`. The December 10 Common Music adaptations used the Common Music
2 Common Lisp implementation. The following POSIX setup keeps both generator libraries outside the
Blue checkout and the distributed app. The revisions identify the dependencies used for verification.
[AthenaCL Python 3 release](https://github.com/ales-tsurko/athenaCL/releases/tag/pregui) ·
[Common Music 2](https://codeberg.org/ormf/cm) ·
[Alexandria](https://gitlab.common-lisp.net/alexandria/alexandria)

The macOS example run used Python 3.9.6 and the Linux x86-64 nGen 2.1.1 executable
in an offline container. The downloaded `nGen211Linux64_041012.tar` had SHA-256
`b63e2ca5bb4a3e461d46138b905009ba318c13e8316fc146774e36a0d6f20008`. When
wrapping nGen, pass the authored input and destination score arguments through
to the executable. [nGen downloads](https://mikelkuehn.com/index.php/ng)

```sh
blue_example_tools=$(mktemp -d)
git clone --branch pregui --depth 1 https://github.com/ales-tsurko/athenaCL.git "$blue_example_tools/athenacl"
test "$(git -C "$blue_example_tools/athenacl" rev-parse HEAD)" = 35b98690e320292ba67a5ffa4e90a428ea64d73b
python3.12 -m venv --without-pip "$blue_example_tools/python"
"$blue_example_tools/python/bin/python" - "$blue_example_tools/athenacl" <<'PY'
import sys
import sysconfig
from pathlib import Path

(Path(sysconfig.get_path('purelib')) / 'athenacl.pth').write_text(sys.argv[1] + '\n')
PY
git clone https://codeberg.org/ormf/cm.git "$blue_example_tools/cm"
git -C "$blue_example_tools/cm" checkout --detach fbb325a33c8b263df845d422e23d4706b1795e89
git clone https://gitlab.common-lisp.net/alexandria/alexandria.git "$blue_example_tools/alexandria"
git -C "$blue_example_tools/alexandria" checkout --detach f283e25efbe9f4323419a138b22ad2fc027f6641

env PATH="$blue_example_tools/python/bin:$PATH" \
  CL_SOURCE_REGISTRY="$blue_example_tools/cm//:$blue_example_tools/alexandria//" \
  ASDF_OUTPUT_TRANSLATIONS="(:output-translations (t \"$blue_example_tools/fasl/\") :ignore-inherited-configuration)" \
  BLUE_ENGINE_PATH="$blue_example_engine" \
  CSOUND_LIBRARY_PATH="$blue_example_csound_library" \
  BLUE_EXAMPLE_AUDIO_EVIDENCE="$blue_example_tools/results.json" \
  pnpm --filter @blue/app test src/main/shared-example-projects.integration.test.ts
```

Set `blue_example_engine` and `blue_example_csound_library` to the absolute paths of the built
sidecar and its compatible stock double Csound 7.0 library. The verifier checks the 67 source and
67 bundled paths independently. It opens each project with the normal loader and compares the
ordinary realtime CSD and host automation against the actual Shared project-audio session. It
captures both masters through natural completion at the authored rate and `ksmps` with a digital
test backend. Loop-enabled examples contribute one traversal and the report records their original
loop setting. Comparisons require the same frame count and every channel sample. Controlled seeds
make randomized examples reproducible. Csound and AthenaCL cases with time-based seeds also run
with their original seeds to verify audible playback through both paths. Unexplained silence is a
gate failure.

On macOS or Linux, use `BLUE_EXAMPLE_SHARD=1/6` through `6/6` with a different
`BLUE_EXAMPLE_AUDIO_EVIDENCE` path for each run. The complete gate requires one `passed` row for
every project in each inventory. Set `BLUE_EXAMPLE_DIAGNOSTIC_FILE` to a relative example path to
reproduce that project wherever the path appears and retain the generated CSDs beside the report. For a
standalone stock Csound diagnostic, set `BLUE_EXAMPLE_REFERENCE_ONLY=1` and `CSOUND_EXECUTABLE` to
the stock CLI.

The [macOS arm64 qualification record](example-playback-verification.md) contains the counts for
both complete inventories.

## 1. One handoff, two real engine lifetimes

1. Build or open the deterministic reference project. It has a fixed 120 BPM four-four Score, drums and bass with onsets on bars 5 and 7, another Track using the same instrument target, a shared automated reverb, an eight-bar stereo stem and a two-bar bass fill. For the independent US1 synth comparison use the fixture variant without the stem. Enable the stem for US2 and the full release workload. Set 1 Bar launch quantization, `ksmps=64` and matched effective profiles. Include two seconds of capture after the arrangement.
2. Select **Render on Play**. Open the project and verify the device is free while editing. Start Score, queue the fill on Bass during bar 4, then queue Return to Score during bar 6. Bass changes once on each prescribed downbeat. Drums, the playhead, unaffected voices and the existing reverb continue. The extra Track and its note-off continue on the same instrument. Stop transport. Verify the device is released after the final use.
3. Select **Always On** and enable project audio. Observe the graph ready with Score stopped. Run again on that same open graph. Repeat with reproducible prior input and an existing reverb tail. Stop transport, check the parked mixer, then use Audio Off and verify release. There is exactly one output owner in each performance and no new project history or dirty flag.
4. Run both digital masters against their independently generated Disk CSDs. Check equal frame counts and every channel through its last tail. Alter one reference sample or suppress a downbeat to verify that the comparison fails. Keep the ordinary, unmodified Score render as an additional control. [Reference details](contracts/parity.md)

## 2. Recover a stem in progress

Overlay a file-backed Track with the fill, then return in the middle of the stem's long fade. Do this in both modes for Original, Sync and Re-Pitch with identifiable source pulses. Also cover reverse/non-unity pitch, mono/stereo, channel changes, cross-sample-rate source, Unicode filenames, cropped range and export with only original media present. A second reader of the same file continues. The resumed sample, fade phase, channel routing and duration match disk. An ordinary synth note crossed mid-span waits for its next authored onset.

## 3. Clips first, scene, stops and Return All

In both modes, launch a Clip from rest. Other Tracks are quiet. Join Score at the current beat. Launch the Clip/Stop/Keep Playing test scene, cancel a queued change from a detached panel, and use Return All with quantization enabled and with None. Verify one effective boundary for each surviving group. Test a missing file before the boundary, a pending change at wrap, an explicit seek and a Score ending while Clips run. Stop All Clips leaves Score-following Tracks and the clock running. Transport Stop ends the performance. Send a late launch/cancel from the preceding transport run after Stop→Play on the same warm graph and revision. Delay audio preparation across an already reserved bar line. Neither can switch a Track in the wrong run or on the following bar. A late response from a replaced project changes neither panel.

## 4. Slow work, failure recovery and project history

- Open a legacy Score and a zero-Track Blue Live Set. Use the established F9 and Blue Live controls. Exercise old sidecar, unavailable output and unsupported orchestra/profile while a source sounds. The rejected shared operation gives a reason and preserves the healthy performance. A terminal device failure gives a recovery action.
- While cold, edit and Undo. Cancel a deliberately delayed preparation, switch projects and close the detached panel. Verify the abandoned document never starts. Change Project Audio Mode from the Power context menu, then Save, Save As, relaunch and reopen to verify application-wide persistence and clean normalized XML. Apply an unrelated change from a Settings window opened before the toolbar change and verify the audio mode persists.
- While Bass is overridden, edit the written phrase and commit, undo and redo. Score stays silent on Bass until Return. Queue Return, then make one more edit or Undo before the bar. Return uses the latest ready accepted revision at the original crossing, or visibly rejects if that revision is unready. Delete the playing Clip and undo. The bin is restored for a future launch and no old gesture fires.
- With project audio off, use **Render to Disk and Play** (Shift+F9) on a project whose DSP exceeds realtime, or a deterministic deliberately paced equivalent for CI. Verify requested duration, whole-project versus selected range and tail in the completed file, which plays at normal speed. Repeat with an idle resident graph. Compare the ordinary generated CSD with the existing control. Keep a real heavy offline example in manual acceptance.

## 5. Release evidence

### Implementation closeout

On 2026-12-14, the macOS arm64 Release sidecar rebuilt from `add04245b`
found double-precision Csound 7.1.0 at `d0a1283ef` and reported a ready
Runtime Score host. All 42 native Release tests passed. The 146 app integration cases
included shared Score and Clips output at 48 kHz with Master, stem and
processed audio comparisons. Four additional shared playback cases passed
at 44.1 kHz. These tests used dummy audio. Hosted correctness also passed
at `add04245b`. [Audio correctness workflow](https://github.com/kunstmusik/blue/actions/runs/49209908991)

A further 52 compatibility, reader admission and mixer edit checks passed
with the current engine. The separate legacy fallback test passed with
the CI-pinned sidecar built from `2e83c3115`. Ordinary Score playback
remained available when that engine declined shared playback.

The [Mac device trials](mac-audio-diagnostics.md) cover the original
launch timing, late requests and comparisons with an independent disk render.

The opt-in workload accepts a raw CoreAudio trace and independently
matches its PCM to the corresponding Master. Eight converter tests and
three focused evidence tests passed. The final packaged device report
and the observation path required on each release desktop are tracked
under [physical audio qualification](../../docs/desktop-audio-qualification.md#physical-audio).

### Csound 7.0 and 7.1 compatibility

On macOS arm64, the Release engine built against the Csound 7.0 SDK passed four
sample-exact Score/Clips handoff cases and three live mixer cases on each of
Csound 7.0.0 (`67fc4649e`) and 7.1.0 (`af9c7fcb`). The corrected Tube Warmth
fixture played Score and launched Clips in Render on Play and Always On with
both libraries. The loader accepts any Csound 7 minor version and checks for
double precision and the required voice-host symbols. The physical device
acceptance matrix remains open.

### Earlier qualification runs

Local candidate evidence was collected on macOS arm64 from the Spec 129 worktree
based on `94ca9b45884de412a0cf4811bdbff34afbcbd9a7`, with stock double Csound 7.0
`1a2665f95a96996a24049d18a6bc7e8a24914693`. The null-backend PCM matrix passed
all eight cases over real POSIX shared memory. Both lifetimes matched the stock
references through the last tail sample and detected the duplicate onset and
lost release controls. The Always On cases measured an audible prior reverb
tail before Play. The separate 44.1 kHz matrix matched the synth-only and
same-rate Original case in both lifetimes. The selected and full compatibility renders produced
192,064 and 864,000 stereo frames at 48 kHz. Compatibility exercised real
current and previous sidecars, an old Score fallback, and the reopened zero-Track
Blue Live Set. The current compatibility suite passed all 15 cases over real
IPC. The full Chrome suite passed 228 cases with four skipped.
The separate Electron smoke drove the normal toolbar and Clips UI in both
lifetimes using the stock null backend. It verified a single musical run across
Launch and Return, cold release after Stop, a parked warm host, and unchanged
project history. The canonical same-rate 48 kHz workload also matched stock
rendering through the natural tail in the actual workbench. The cold capture
contained 868,800 stereo frames and the warm capture contained 868,096, including
each run's observed prefix. The strict application cases separately verified a
cancelled Return, a rejected request and a subsequent applied Return in both
lifetimes. The two late-media cases kept the previous source past the
reserved boundary, and the two transport cases exercised Clips-first Join,
seek, wrap and a scoped one-shot end.
Explicit file-backed Clip entry passed at both rates in both lifetimes. The
Clip entered at beat 3.25 and stopped at the end of its authored interval
while another Track continued reading the same original file.
The published `67fc4649e57396bebae029249e789911b6483981` Csound 7.0.0 build
passed six prepared native reader profiles, including fractional and negative
initial positions and cross-rate input. It also passed 20 fresh application
comparisons with the Release sidecar. These covered eight 48 kHz handoff cases,
four 44.1 kHz handoff cases and eight performed timeline cases. The performed
reference places exact half-block onsets in the incoming block while preserving
authored note times and durations. Independent Sync re-entries use separate
stock reader instances so they start with their own processing state.
Shared AudioClip readers now require prepared PCM and a qualified entry before publication
can replace an active revision. The real sidecar refused unsupported Score audio, a missing
reader descriptor and a launch of the unpublished Clip while keeping the incumbent Clip on
the same run. The native Stock comparison also refused missing, non-finite and over-budget
media and a future cursor outside the supported range. The generated shared instrument
reads prepared PCM exclusively. The legacy reader suite still passes. With this
admission policy enabled, the published Stock build passed all eight 48 kHz and
four 44.1 kHz application handoff comparisons across both lifetimes.

The real sidecar also reported a startup budget refusal with the Score
recording and Track names. A rolling reader refusal identified the Clip and
Track, and its retry returned the same reason. The incumbent Clip stayed on
the same run with no recorded release. Native checks distinguished rate
support, non-finite samples, capacity and unrepresentable entry positions.

The convergence cases verified that a mixed **None** scene applies together,
direct bin Stop targets its sounding instance on a timed grid, and Stop All
leaves Score following on a Track with only a pending launch. Both lifetimes
accepted more than 128 consecutive synth retriggers, then released the retired
bindings. The browser checks matched pending beat, pass, Clip and failure
feedback in the docked and detached windows.
Workspace tests, lint, the HTML manual and package-input checks passed locally.
All eight native integration cases passed with the published Csound build.
With the locally installed Dec 5 build, the existing metering benchmark
exceeded its timing budget on both the baseline `94ca9b458` and the candidate.

The packaged macOS arm64 snapshot before phase 9 passed metadata, resource,
project round-trip and incompatible-sidecar checks. The normal workbench
performed Play, Clip Launch and Return through CoreAudio. All four masters
matched the local stock Csound through the last tail sample.

| Project sample rate | Render on Play stereo frames | Always On stereo frames |
| --- | ---: | ---: |
| 44,100 Hz | 794,944 | 796,864 |
| 48,000 Hz | 864,768 | 867,328 |

The `app.asar` SHA-256 was
`0824b8f1796d14f911e2ec7cdcf8e6c9223fcc07cc245797ca3a5c4b41dcd1c7` and the
sidecar SHA-256 was `f4f9b0d1d97b2ba67fc41b9b2743367a1da0fb56c9dc036954fd8366c80cbc80`.
These runs establish packaged playback and master parity. The driver timing
and continuity criteria require aligned traces and the complete run count.

After phase 10, all 20 published-stock sample comparisons and 25
compatibility and reader admission cases passed again. The packaged macOS
build passed its startup and project checks. Its 48 kHz CoreAudio masters
matched stock Csound through the tail at 864,768 frames in Render on Play
and 870,528 frames in Always On. The verifier discarded one combined smoke
capture with two Play commands. The isolated Always On capture contained
one Play command and passed. This build's `app.asar` SHA-256 was
`13e9a26df3211f0fc8c6b944b7d11a3e41d21433c742df9891e42757fe57e233`
and its sidecar SHA-256 was
`385b49b6dcca41e80cf1f33902590b5a0ed562819e467b4b12d4b6de2a509554`.
The final workspace run, lint, manual build and package-input verification
passed. The complete Chromium rerun passed 228 cases with four skipped after
a waveform paint test timed out alongside a parallel build. All eight
published-stock native integration cases passed.

The first Windows runner found two stock-render fixtures that embedded
native Windows paths and a managed Blue Live startup that enabled Csound
line input on an unused pipe. Both fixture paths now convert at the
embedded Csound boundary. The same published Windows Csound DLL
`44d1c5821ed545ccd155d231970b53a8ea0b633c` reproduced the stall under Wine.
With the line reader disabled, the probe's submitted note advanced the
engine and set its expected channel to 293. Explicit `-L` options keep
their operands, and managed Blue Live supplies EOF to the unused stdin
handle. The same Windows DLL played the note with explicit stdin at EOF.
Both saved Set variants passed over TCP on macOS.

Linux CI passed all exact comparisons and exposed a Stop race after a
history edit. The regression advances a real native revision after Stop
preflight. Both lifetimes then retry Stop for the same owner and run and
reach the expected stopped state.

An Apple Audio System Trace diagnostic captured 49 `BuiltInSpeakerDevice`
hardware writes of 256 frames. The nearby 512-frame events were
`AVVCAggregateDevice` reads. AUHAL can submit silence while its asynchronous
queue is waiting, even when the HAL callbacks show no gap. Qualifying the
512-frame output profile requires a separate validated driver trace or
loopback with native-to-device frame anchors at both ends of the capture.

Run the packaged application on macOS arm64, Windows x64 and Linux x64 with the actual device, both rates and lifetimes. Take a master capture and applied-action record for each. Exercise cold preparation, warm reuse and simultaneous reader entry. Run the reference workload and counts, record physical period, p99/max, xruns and continuity, and compare the standalone CSD according to the [device contract](contracts/parity.md#reference-device-run). Use `pnpm --filter @blue/app test:performance:engine` on each controlled machine as extended by the implementation tasks. Attach raw results, device/backend and build identifiers to the acceptance record. Missing device evidence leaves the corresponding release qualification open.

### Prepare and verify the packaged workload

Set `BLUE_SHARED_PLAYBACK_DEVICE_PROFILE=1`, `BLUE_SHARED_PLAYBACK_DEVICE_MODE=prepare`
and `BLUE_SHARED_PLAYBACK_DEVICE_EVIDENCE_DIR` to an absolute evidence directory
outside the workspace. Run `pnpm --filter @blue/app test:performance:engine`.
This creates each authored `fixture.blue`, its sibling `stem.wav`, and a
`manifest.json` with both source hashes in `workload/<sample-rate>/`. Preserve
these three files for the verifier. Launch the installed application binary
with a unique `BLUE_SHARED_PLAYBACK_CAPTURE_PATH` under
`<sample-rate>-<lifetime>/pass-01/master.bluemast`
through `pass-08`. Use **Render on Play** or **Always On** as named by the
profile directory (`renderOnPlay` or `alwaysOn`). Keep that host from Play
through natural completion. Use **Audio Off** after completion in Always On to
write the master and adjacent `.actions.json` file. The capture holds about
43 seconds at 48 kHz, including the warm prefix. Stage the fixture and configure
the device before starting the capture.

Quit other Blue instances before launching the installed build with these
environment variables. Set the device rate to match the fixture and verify
the hardware period through the driver. Open `fixture.blue` and start Score
from the beginning. During bar 4, launch the **Fill** clip on **Bass**.
During bar 6, select **Return Bass to Score**. Let Score finish naturally.
Keep the captured master and its action record together.

With the same evidence directory set `BLUE_SHARED_PLAYBACK_DEVICE_MODE=verify`
and run the same performance command. The verifier expects eight passes per
rate and lifetime, and renders a stock comparison from the hashed project and
stem plus the applied launch and Return. Keep `profile.json` in the profile
directory and `driver.json` beside each native capture. Attach the original
driver trace and independently measured native/device frame anchors for the
beginning and end of each capture. Record the actual device, negotiated
512-frame period, clock and xrun source. Missing or unreliable device
observations leave that profile inconclusive.

#### Verify a raw CoreAudio capture

Use the [CoreAudio observer and sidecar wrapper](../../docs/performance-testing.md#macos-coreaudio-capture)
with the shared playback workload. Set `BLUE_COREAUDIO_FIXTURE_CAPTURE_PATH`
to the same pass directory's `coreaudio.trace` and keep
`BLUE_SHARED_PLAYBACK_CAPTURE_PATH` set to its `master.bluemast`. Close
the engine before generating the normalized callback record.

```sh
node scripts/performance/convert-coreaudio-fixture.mjs "$trial"
```

Keep the original `coreaudio.trace` with `driver.json` and the native
Master. The verifier recomputes both PCM anchors, checks the intervening
frames and verifies that the normalized callback record agrees with the
raw trace. The per-pass evidence records the CoreAudio device ID, raw
trace SHA-256, compared frame count and any verified stock close fade.
A device PCM mismatch or a shift between the two independently matched
anchors fails the pass even when callback timestamps remain continuous.
Keep the original capture if that failure prevents the converter from
creating `driver.json`. Verify mode reports the measured PCM failure
without callback statistics and still runs the independent stock replay.
An incomplete capture or mismatched normalized record with no measured
PCM failure leaves the pass inconclusive. Verify mode exits nonzero for
either verdict.

Use this path for qualification only after confirming the 512-frame
hardware period and clock alignment on the selected device. For other
drivers, use a validated external observation with its raw output and two
independently measured anchors. The packaged device runs are tracked under
[physical audio qualification](../../docs/desktop-audio-qualification.md#physical-audio) for T043 and T046.
