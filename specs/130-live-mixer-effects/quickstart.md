# Validate live mixer editing

## Implementation closeout

The [edit verifier](../../packages/blue-app/src/test-support/live-mixer-device-edits.ts)
tracks native audible order and project-history revision separately. Its
[regression cases](../../packages/blue-app/src/main/live-mixer-device-edits.test.ts)
exercise nonconsecutive revisions, late acknowledgements and rejected edits.

On 2026-12-14, the macOS arm64 Release sidecar rebuilt from `add04245b`
passed all 42 native Release tests against double-precision Csound 7.1.0
at `d0a1283ef`. The 146 app cases passed with dummy audio and included
live mixer transitions compared against independent disk output. Hosted
correctness passed at the same Blue revision. [Audio correctness workflow](https://github.com/kunstmusik/blue/actions/runs/49209908991)

Record stable-candidate build and functional results under
[candidate verification](../../docs/desktop-audio-qualification.md#candidate-verification).
Matched physical runs and the historically silent output buffer remain in
[physical audio qualification](../../docs/desktop-audio-qualification.md#physical-audio) and
[macOS audio investigations](../../docs/desktop-audio-qualification.md#macos-audio-investigations).

## Reproduce the existing evidence now

From the repository root, use a stock **double-precision Csound 7** library and its matching plugins. Set `CSOUND_LIB` to the native shared-library path. The [probe guide](probes/README.md) includes the fixture inputs, prerequisites, commands, hashes and negative controls. The two probes are independent of a Spec 130 application build.

```sh
pnpm --filter @blue/data build:cjs
probes=specs/130-live-mixer-effects/probes
probe_dir=$(mktemp -d)
node "$probes/make-send-project.cjs" "$PWD" "$probe_dir"
CSOUND7RC='' python3 "$probes/send-null.py" "$probe_dir/generated.csd" "$CSOUND_LIB"
CSOUND7RC='' python3 "$probes/cold_probe.py" "$CSOUND_LIB"
```

Expect exact matches for **3,088 stereo frames** during reorder/restore and **1,536 stereo frames** during cold insertion. Wrong order, wrong tap and resetting the echo must be detectable. Inspect the reported first differing frame. These results establish feasibility on the tested builds.

## Exercise the implemented feature

Use a saved project with two sources feeding separate strips, a feedback delay and waveshaper straddling a send, a return with reverb, and an independent Master delay. Include a short impulse, a sustained note, an automated control and a looping clip, so resets, timing gaps and wrong bindings are audible. Start from the saved baseline for each row.

| Check | Action | Expected observation |
| --- | --- | --- |
| Score | During ordinary Score playback, move a waveshaper across a send while an echo rings. Use Push Up/Down and drag. Repeat using the whole-CSD path and an eligible Runtime Score project, including a first insertion into an initially empty chain. | The send changes once at the applied block. Track playhead, long note, unrelated reverb, Master and meters continue. Moving it back restores order with the same ringing echo. |
| Clips | Launch a looping Clip. Insert a previously unused library effect, duplicate it, change one copy's control, then cut it. Repeat while a different clip launch is queued. | Immediate edit after preparation, independently controlled copies, clean removal and intact clip phase. The launch still occurs on its original musical boundary. |
| Shared session | Play Score and Clips on different Tracks, move an insert across Pre/Post and across strips, then Undo. Repeat during a scheduled handoff using both audio lifetimes. | One active owner, correctly metered routes, no doubled signal, silent block or device reopen. Moving or restoring an effect does not reset the other Track. |
| Bypass and removal | Excite a feedback delay ahead of a Send. Disable and enable it, both during and after the fade. Cut it and Undo during and after the fade. Repeat on adjacent effects. | The chain blends from wet to dry in 10 ms while the input continues. The downstream path hears the blend once. Disable pauses the processor. Enable resumes it, and Undo after removal starts fresh state. |
| History and file | Perform add → move → remove and traverse Undo/Redo. Save while an edit is pending, and after a deliberately unapplicable edit. Reopen and inspect the file. Exercise Cut/Paste, duplicate, cross-strip drag, a cancelled drop and a no-op. | One semantic entry per committed gesture, saved baseline and dirty state are accurate, settings and automation follow the correct instance. Save records the authored chain. Fresh playback starts with fresh processor histories. |
| Failure and lifecycle | Reject a malformed definition, a failing global initializer and a request over capacity. Issue Undo/Redo during preparation, Stop with Audio On retained, then Audio Off, device loss or project switch. Keep the rejected change authored and apply a separate valid move. Then correct or Undo the rejected group. With Always On parked, edit before resuming Score or Clips. | A valid independent move sounds even while the prior rejection remains. The next Play in the parked project uses the adopted mix without recompiling or moving the clock. No normal “Playback failed” or reopen warning for a successful edit. Diagnostics identify actual failures. Late completions and control writes cannot reach any subsequent owner. |
| Layout | Put the first stereo-generating effect on a mono Track, move/remove the last one, and include a stereo fade at the switch. Repeat on existing supported wider outputs and a deliberately incompatible effect. | Correct pan law, channel order, per-strip/return/Master meters and fresh Disk parity. An incompatible edit leaves existing playback intact. |

## Run the shipping-path comparisons

1. Capture native-precision output before conversion to the device. Record build and Csound/plugin versions, sample precision, sample rate, `ksmps`, device buffer, `0dbfs`, initial project, input/automation and source event order. Use deterministic source fixtures, seeds and media.
2. First compare an unchanged session and a new session after save/reopen with the ordinary direct Disk CSD. Next perform edits and record every applied frame, sequence and payload. Independently replay those operations in one stock standalone, score-controlled CSD with explicit processor and send calls. Include the full edit fades and remaining natural tails. Check all channels, total frame count and first difference without alignment shifts or tolerance.
3. Include the existing frame-384/960 reorder, cold insertion and failure, a one-block-late transition, wrong send tap, reset delay, wrong fade, duplicate processing and wrong control owner. Verify the negative cases really diverge. Keep deterministic acceptance in ordinary CI on supported desktop platforms. Missing Csound, an absent plugin or an empty comparison is an unverified case.
4. Use fake clocks and resource counters to exceed the available slot count many times over sequential add and remove cycles, with distinct cold definitions as well as repeated presets. Show that occupied resources, definitions and mailboxes stay bounded and that a new edit succeeds after reclamation. Also fill the pool with bypassed or fading effects, decline one edit, reclaim a processor, then add again.

Use these workspace commands once the implementation tasks have registered the new suites. The repository's native package and [performance guide](../../docs/performance-testing.md) describe the engine build and physical test environment.

```sh
pnpm --filter @blue/engine-native build
pnpm --filter @blue/engine-native test
pnpm --filter @blue/engine-native test:integration
pnpm --filter @blue/data test
pnpm --filter @blue/engine-client test
pnpm --filter @blue/app build:main
pnpm --filter @blue/app test
pnpm --filter @blue/app test:browser
pnpm --filter @blue/data docs:api
pnpm test
pnpm lint
git diff --check
```

### Focused verification of the 10 ms policy

The performed Mixer and shared Score reference suites passed all 37 tests
with stock double Csound 7.0. The comparisons cover sample-level wet/dry
gain, bypass state, fresh DSP on removal Undo and current-position
automation. The topology checks include moving an effect, removing a return and a
single edit that moves and bypasses a processor while removing its former
strip.

```sh
BLUE_REQUIRE_CSOUND_AUDIO_TESTS=1 pnpm --filter @blue/data test csd-performed-mixer.test.ts shared-playback-reference.test.ts
```

## Cross-platform stock audio results

The results here and the local and device records below include tests of the previous 10-second removal policy. They remain historical evidence. For the current behavior follow the listening and comparison steps above.

At `4310911f0`, the production Blue Engine and double-precision Csound 7
passed the audio suite on macOS arm64, Windows x64 and Linux x64. Each runner
exercised Score, standalone Clips and shared playback, including a first-time
insert, reorder across a send, tail retirement, Undo and Redo. The native test
inserted and retired 160 distinct effects in one project Csound instance and
checked slot reuse after each tail. At the compiler budget limit, a new insert
was refused and a revision requiring no compilation still took effect.
[Stock audio CI run](https://github.com/kunstmusik/blue/actions/runs/48186696123)

## Local stock integration results

The macOS arm64 null-audio matrix exercises whole-CSD Score, qualified Runtime
Score, standalone Clips, simultaneous shared Score/Clips and an Add while
Always On shared audio is parked. It uses the ordinary Add dialog request and
Effects Library Paste command. Two independent Butterworth filters enter at
their acknowledged frame in the same project Csound instance. The fixture
uses an embedded UDO and separate numeric and file-selector values. The
independent stock Disk CSD matches the native Master capture. Omitting each
addition changes the expected samples at its audible transition, and the
unchanged channel stays sample-exact. A valid delay opcode with an invalid
initialization argument leaves the current generation and audible graph intact.

The wider Score fixture repeats the cold comparison with four output
channels. The mono-file Track verifies its first stereo effect switches the
panner on the adoption block. A shared fixture holds a Clip switch on a
quarter-note boundary during cold Add and matches both transitions exactly.
While the standalone Clip plays, the app also exercises a Library drop,
Duplicate and a two-effect Paste in one adoption. A mono
insert into that stereo chain is refused while the prior audio keeps playing.
The Track-free **shared Csound Score** case prepares the mixer in the shared
owner and checks the new effect, a library paste and a refused initializer
against the independent stock reference while the same engine keeps playing.

```sh
BLUE_ENGINE_DISABLE_SHARED_MEMORY=1 BLUE_REQUIRE_LIVE_MIXER_COLD_TESTS=1 \
  pnpm --filter @blue/app test src/main/live-mixer-playback.integration.test.ts
```

Set `BLUE_ENGINE_PATH` to the matching sidecar and `CSOUND_LIBRARY_PATH` to the
stock library, and place its matching CLI on `PATH`. The shared-memory setting
allows the suite to run in a sandbox that denies `shm_open`. The cold suite
tests the defaults that Blue negotiates for a compatible session. Use
`BLUE_REQUIRE_LIVE_MIXER_TESTS=1` to run the separate compatibility suite. Its
harness selects a fixed mixer without a cold bank and also covers early edits
during startup and whole-CSD fallback when native Runtime Score rejects the
selected profile.
The deterministic Runtime Score test opts into the 48 kHz stereo
64-frame null profile on each CI platform.

The same default matrix passed with October 21 (`67fc4649e`) and December 5
(`1a2665f95`) double-precision stock Csound. Its whole-CSD case cuts the
new effect through the ordinary Library transfer adapter and waits until the
ten-second drain retires. It uses the real Undo path and compares fresh
processor state and restored controls to the stock reference. The tests
check the authored ID and the exact output separately. Native stepped tests
also race the retirement boundary and
restore the same controlled effect through 40 cycles on each stock build.
The native `--cold-instrument` test inserts and retires 160 distinct effect
bodies in one Csound instance. It checks the first block of each effect
and the released processor count after each tail. Both stock builds passed.
Csound retains some compiler memory after it releases an instrument. In a
separate 4,096-replacement test, resident memory grew from 30 MB to 173 MB
even with a repeated body. Blue limits each session to 1,024 compiler
submissions and 16 MiB of submitted source. Cleanup and failed submissions
consume this budget. Moving an existing effect continues to work at the limit.
The stock tests also refuse a missing opcode and attempts to mutate project
globals, channels, or tables during preparation. They cancel an initialized
processor before publication and compare the continuing native output to the
independent stock CSD.

The 48-insert device fixture uncovered a stock Csound diagnostic that also
occurs during successful allocation. With the packaged app's message flags,
both stock builds accepted **Cold crossfeed** in that same project instance.
A separate test verifies that a real initialization error still preserves
the preceding mix.

The reconciliation suite covers a lost acknowledgement with two newer
authored commits in flight, rebasing against the native owner's exact audible
order, and deferring further publication until that order is known. Protocol
tests check the native sample frame and independent project and audible
revisions. The whole-CSD Score fixture also commits a move while project audio
is still starting and verifies the first adopted graph on that same engine.
Another test saves while an effect rings, simulates device loss by
ending the test sidecar, and reopens the project on a new engine while an
actual old acceptance receipt remains delayed. Only the new document and
generation own audible state after reopening.

A new Library copy has its own cutoff automation sampled at the current
transport position from its first performed block. A warm echo's control
stays fixed while it drains across a transport automation step, then resumes
the current authored value on Undo. The Chromium file selector and detached
history tests exercise two copies with the same internal widget ID. Native
ownership tests retain queued writes across a move, reject stale
incarnations after removal, and compare both live copies and restored values.
The Runtime Score and shared fixtures also edit the active Library copy's
cutoff lane during playback. The new curve is compared sample for sample
across its next transition at beat 2, with the previous lane as a negative
control.

The standalone automation test runs the native cold mixer with a non-flat
lane at 300 BPM. On October and December stock libraries, it compares every
sample from frame zero through a cold Add after beat 2, a Move, a frozen
drain, Undo at the current beat, and a Clip relaunch on the same grid. A
second run inserts the effect while Stop All has silenced the Clip source.
The independent right-channel markers confirm that both the Stop All
silence and the quantized relaunch occurred. The launcher clock starts at
zero on a fresh performance. Runtime Score keeps its pause and seek
position, and parked Shared audio holds the Score position across additional
device blocks. An independent app capture measured a gain of 0.325 at the
first applied sample in active Clips and 0.525 on a later Add after Stop All.
The next two beat steps produced 0.425 and 0.525 in the first run and 0.625
and 0.725 in the second. Whole-CSD and Runtime Score followed the ramp from
their playheads. Always On held 0.125 while parked and advanced after Play.
These are null-output checks. The separate physical verdict below still
applies.

The shared playback fixture also runs an ordinary Score automation ramp on
the reverb return. Csound assigns named instruments the first available
number, which determines whether automation runs before or after BlueMixer.
The live helper instruments use Csound's later named-instrument group.
The native output and the independent Score render match on both October
and December stock builds, including the first affected control block.

The stock native coincident-boundary test applies a source handoff, a mute/solo
ramp, and a move across a Send at frame 2,304. It verifies the initial gates
and compares all 4,096 stereo frames of dry, peer, send, return, and Master
audio alongside each mapped meter. Delaying the gate or Mixer move by one
block produces a mismatch at the intended boundary. Run the
`test_live_mixer_audio --coincident` case with the matching stock Csound.

The main history suite also saved and reopened authored Mixer state while an
edit was pending or refused. Its stock Disk render matched the reopened
authored sequence, and the previous audible sequence served as a negative
control. Chromium covered ordinary Mixer and detached effect-editor gestures.
The full Quarto manual built with the updated Mixer and Clips chapters.

All 14 native integration tests passed with the October stock library on the
reference Mac. With December stock, 13 passed. The 64-strip metering soak
exceeded its 72.56 µs budget on both the candidate and the pre-feature Blue
build (`450662c30`). Running the same metering orchestra directly in Csound
took 88.49–89.14 µs per control block with December stock and 9.45–9.47 µs
with October stock. The paired logs and standalone reproduction were retained on the reference Mac.

## Physical device acceptance

Use the packaged Blue application with its matching shipping engine on macOS, Windows and Linux and a real output device. After T037, run `pnpm --filter @blue/app test:performance:engine` with `BLUE_ENGINE_PATH` selecting the same engine and `LIBCSOUND_PATH` selecting the tested stock library. Exercise actual Mixer gestures through the packaged app as well. Run Score only, Clips only and a combined Score and Clips performance through project audio. Include an ordinary whole-CSD Score from the baseline build in the matched comparison. Cover active Render on Play, active Always On and an edit while Always On is parked followed by Play. Record each path's negotiated capability. Exercise a null-only Runtime Score profile in deterministic native acceptance and label it as such. Measure callback entry/exit at the actual device boundary; timing the internal Csound control-block loop alone cannot establish SC-004. Use the same machine and device settings for each paired direct/interactive measurement. Record native backend, buffer sizes actually opened, CPU, OS, library build, project revision and run order. Pair 48 active stateful inserts with the direct mixer at 48 kHz/`ksmps=64`. Replay a fixed add/reorder/remove/Undo/Redo sequence with another reverb ringing. Repeat at a 512-frame callback and the smallest supported buffer in the declared configuration. Include the historically measured 44.1-kHz/512-frame configuration for comparison where supported.

Measure paired steady-state CPU difference as percentage points of one performing core. Separately log request-to-ready and ready-to-applied frame delay, callback p99 and worst elapsed time, device overload/dropout counters, output timestamp continuity, native memory high-water and live-versus-reference PCM. Warm up, run alternating paired trials on the controlled host and archive raw observations. Require the [specification's acceptance thresholds](spec.md#success-criteria), including zero missed deadlines through the active edits. Hosted CI can verify correctness and package builds. An absent device, inadequate workload, unmatched profile or inconclusive timing leaves that platform's physical check open.

### Physical mixer workload

The performance runner selects this workload with `BLUE_LIVE_MIXER_DEVICE_PROFILE=1`.
Normal desktop project audio uses the dynamic mixer when the project mixer is enabled.
The device harness selects a direct stock-mixer baseline only for an explicit paired capture.
Physical qualification remains open.
The **AudioClip acoustic correctness** workflow publishes the same files in the
`live-mixer-device-project` artifact. Extract the folder beside a copy of the
matching PR installer. Open `fixture.blue` with `stem.wav` still beside it.
Set `BLUE_LIVE_MIXER_DEVICE_EVIDENCE_DIR` to an absolute directory.
Use `BLUE_LIVE_MIXER_DEVICE_MODE=prepare` to write `workload/fixture.blue`,
`stem.wav`, `cold-crossfeed.xml`, `direct.csd` and their workload manifest.
Open a working copy of the fixture beside its stem. Keep the prepared originals
for reference replay. Use `BLUE_LIVE_MIXER_DEVICE_MODE=verify` after capture.
Both modes use `pnpm --filter @blue/app test:performance:engine`. The report is
written under `packages/blue-app/performance-results/live-mixer-device/`.

The fixture has 48 enabled stereo processors across eight Pre and Post chains,
including a shared reverb. Use the same 48 kHz device and 64-frame control
period on both sides of each pair. After a steady interval with at least one
second of recorded performing-thread CPU time coverage, perform these five
edits during the interactive pass. Leave the original chain sounding in the
direct pass.

1. On Orchestra strip **1**, move **Delay 2.3** down across the **Shared Reverb** Send.
2. Insert the supplied **Cold crossfeed** effect at the start of Master Pre.
3. Remove **Delay 1.1** from Orchestra strip **1** Pre.
4. Undo while playback continues and verify that the effect starts with fresh state.
5. Redo and capture the short fade and the remainder of the passage.

For each of `score`, `clips` and `shared`, test `renderOnPlay` and `alwaysOn`.
Use 512 frames and the smallest supported physical buffer. Run four pairs at
each buffer, alternating direct-first and interactive-first. During setup for
Always On, also move an effect while parked and verify its placement at Play.
Launch the same packaged Blue and sidecar for each pass. Set
`BLUE_LIVE_MIXER_DEVICE_VARIANT=direct` for the baseline and `interactive` for
the edit pass before opening Blue. Open the same `fixture.blue`, use the same
transport and source launches, and point `BLUE_LIVE_MIXER_CAPTURE_PATH` at
`master.bluemast` in that trial’s directory. The direct variant compiles
ordinary stock effect calls and retains metering. For the interactive pass,
also point `BLUE_LIVE_MIXER_EDITS_PATH` at a fresh `edits.jsonl` in its trial
directory. `direct.csd` is the fixture’s standalone Disk render for inspection.

Use directories of the form
`<profile>-<lifetime>/<buffer>/pair-1/{direct,interactive}/`.
Put the actual device, backend, host, smallest buffer, build, installer hash
and adapter calibration in the profile's `profile.json`. Each trial contains
`observation.json`, native master, raw performing-thread and resource traces,
source transport events and `driver.json` with two frame anchors. The typed
format and evidence validations are in the [device verifier](../../packages/blue-app/src/main/live-mixer.performance.test.ts)
and the [driver reader](../../packages/blue-app/src/test-support/device-performance-evidence.ts).
The verifier independently replays authored operations, input and actual
effective frames using stock Csound in a clean directory. It compares every
captured channel, reports CPU, deadlines and resource observations and leaves
missing or invalid device evidence open. [Performance guide](../../docs/performance-testing.md#measure-edits-to-a-running-mixer)

Spec 129 initially kept the old mixer graph sounding after an effect edit.
This feature's qualified edit path supersedes that restriction for effects.
Blue Live and Disk retain their existing lifecycles.

### Windows and Linux listening handoff

The `live-mixer-device-project` artifact includes a launcher and the
[Windows and Linux guide](../../scripts/performance/README-live-mixer-device.md).
Use the matching installed Blue to capture ordinary Mixer edits, the reported
output configuration, performing-thread CPU and native Master audio from an
isolated trial. The guide shows how to add Windows WPR or Linux PipeWire
diagnostics and identifies the additional evidence needed for full device
timing acceptance.

### Mac desktop gesture check

On December 8, 2026 the packaged arm64 app played the 48-effect fixture on
MacBook Pro Speakers with stock double Csound `1a2665f95` and a negotiated
256-frame CoreAudio output at 48 kHz. The ordinary Mixer's Push Down moved
Delay 2.3 across its Send. Remove, Edit → Undo and Edit → Redo acted on Delay
1.1. Each run retained one engine generation for all four edits. These stereo
frame counts come from the closed native master captures after the final tail.

| Playback | Project audio | Frames |
| --- | --- | ---: |
| Score | Render on Play | 551424 |
| Clips | Render on Play | 550400 |
| Score and Clips | Render on Play | 645632 |
| Score and Clips | Always On | 655872 |

The sidecar SHA-256 for these gesture checks was
`8226cbaaf8674f2022ae31d4565e16855fa2d732b872c0e8c52466d94568adb4`.
Apple Audio System Trace captured a short window with 40 named built-in
speaker writes of 256 frames. The 512-frame events in that window were reads
from an aggregate device. The speaker sample covers only part of the run.

In a second packaged Score run, stock AuHAL opened the same speakers with a
512-frame buffer. The ordinary Mixer editor created **Cold crossfeed** during
playback with 48 existing effects. The move, first insertion, removal, Undo
and Redo took effect at frames 50176, 130560, 140800, 142336 and 143872 in
one project engine generation. All 630784 captured stereo frames, including
the final tail, matched the independent stock performance exactly. Omitting
the insertion from the reference first diverged at frame 130560. The captured
64-bit PCM SHA-256 was
`4d50c5b2daa7671651f4a3fdd92cd9bcf8ee65f2be57c496a366b94110537c33`.

### Mac CoreAudio deadline and continuity measurements

An opt-in [AuHAL observer](../../docs/performance-testing.md#macos-coreaudio-capture)
recorded the complete callback timeline and stereo float output for the
packaged 48-effect Score Render on Play workload on December 8, 2026. The
MacBook Pro Speakers ran on macOS 27.0.1 at 48 kHz with 64-frame Csound
control blocks and stock double Csound `1a2665f95`. Requested Csound buffers
were `-b256 -B512` for 256 frames and `-b512 -B1024` for 512 frames.
The packaged sidecar SHA-256 was
`eca14326a405f854d59122f05bfc6d9491799e71ec0c005b3fdf43509e2a5f8b`.

| Actual callback | Variant | Performing core | Callback p99 / worst | Physical PCM |
| --- | --- | ---: | ---: | --- |
| 256 | Direct | 6.508% | 11.5 / 62.8 µs | All 768064 frames matched |
| 256 | Five Mixer edits | 6.547% | 12.2 / 154.9 µs | All 768064 frames matched |
| 512 | Direct | 5.482% | 47.4 / 242.3 µs | All 768064 frames matched |
| 512 | Five Mixer edits, repeat | 6.336% | 49.7 / 337.8 µs | One inserted 512-frame silent buffer |

The 256-frame pair had 3001 aligned callbacks per run, with zero missed
deadlines, overloads or timestamp gaps. The paired steady-state CPU difference
was +0.039 percentage points. The five edits took effect at frames 113664,
145664, 156672, 159232 and 161024. The native Master matched the stock reference
through the final tail. Omitting the new effect first diverged at frame 145664.
The native PCM SHA-256 was
`a1a0c397c4718e13e3997f416fa2345789619de2f052b8bec132615bbdd2ef54`.

Both 512-frame edited runs met every measured render callback deadline and had
no HAL overload notifications. The output contained a complete inserted silent
buffer at native frame 266240 in the first run and at frame 94208 in the
repeat. The repeat's silence preceded its first Mixer edit. The native Master
and stock replay still matched in both runs. The 512-frame direct trial and a
separate live-dispatcher trial with no edits had continuous output. In the
first edited run, native status at frame 752000 reported 48 active effects, no
draining effects and one audible retirement. It reported 49 resident
allocations and an audible ownership high-water count of 49.

The local evidence includes callback PCM, the native Master, exact CPU endpoints,
edit receipts and stock comparison logs. The Mac 512-frame continuity failure remains open.
The 256 result covers one Score pair. Repeated pairs, other transport/lifetime
profiles and physical Windows and Linux results are still required for T038
and SC-004.

#### Committed candidate follow-up

The packaged sidecar `fb77eae26053a94c9bcb436a9c87b17567db1d9930f169bc39252011f0c4e9c8`
completed a newer 512-frame Score pair on the same hardware and stock
runtime. Both runs matched all 768064 frames, with 1501 aligned callbacks
each and zero missed deadlines, HAL overloads or timestamp gaps. Direct
callback p99 and worst were 43.4 µs and 60.7 µs. The edited run measured
47.7 µs and 210.5 µs. Steady performing-thread CPU changed from 5.584% to
6.447%, a difference of +0.863 percentage points. The real first Add took
effect at frame 150528 in the original engine generation. The complete
edited native Master matched stock Csound. Omitting Add first diverged at
frame 150528. The native PCM SHA-256 was
`c14feb0d02110d3da6f3e76dcb580e30e3380a5bbb2c3748cebdc9c1769152c6`.
The raw trials are `committed-512-direct` and `committed-512-interactive`
under the local evidence directory above. The two previous 512 failures
remain part of the record.

Two separate 256-frame BSB control checks used this same packaged sidecar.
In both Shared and standalone Clips, the numeric slider silenced and
restored only the left channel. Clearing the File Selector silenced only
the right channel. Dropping the original file restored the right channel
while the left continued. Each run kept one engine generation. The full
device PCM matched 299520 native frames in Shared and 201984 in Clips.
The Shared receipts place Play at frame 1280 and Bass Fill at frame 97280,
order 0, entry beat 0. Standalone native feedback observed the fixture's
active first cycle at frame 3008 with phase 3008, placing its launch at
frame 0. Both launches map to their actual project clip and take the
terminal frame from the sidecar's stopped transport event. The raw trials
are `committed-shared-controls` and `committed-clips-controls`. The complete
cross-platform qualification remains open.

#### Standalone Clips source and timing evidence

A separate 256-frame standalone Clips pair on that package recorded a
verified Bass Fill launch at frame 0 and confirmed both terminal frames
through the sidecar's stopped notifications. The independent stock replay
matched 668928 direct and 829440 edited native frames. The omit-Add
reference first diverged at the applied frame 146688. Standalone dispatches
immediate stock notes on the next control block and preserves authored
order for equal-time starts. The reference models that schedule separately
from the Shared Score/Clips stock-clock behavior. Applying the Shared
timing to this standalone capture first differed at frame 33025.

The direct device PCM matched its native Master through the final callback.
The edited device stream inserted 256 silent frames at native frame
160256 while its AUHAL callback and timestamps remained within deadline.
The digital replay and the physical failure are both retained in
`committed-clips-direct256` and `committed-clips-interactive256` under the
local evidence directory.

#### Shared Stop reference

At 256 frames, the packaged sidecar
`b7ed84227d34743b44f994b78aedbdd97898615eeb1eed32d6d94a59d41baf48`
recorded paired Shared performances on the MacBook speakers. Native Play
was observed at frame 1280 and Bass Fill at frame 97280. The direct and
edited performances applied Stop at frames 750848 and 750592, then reached
engine shutdown at frames 751616 and 751360. The independent stock renders
matched their complete native Masters. Omitting Stop first changed audio
one control block after the observed Stop in each render. Omitting the new
effect changed the edited render at its applied frame 240640.

The edited device output matched all 751360 native frames. The direct
device inserted 256 silent frames at frame 77056 before the Clip handoff.
The renderer callback lasted 2.67 µs and the device timestamps
advanced continuously. Both the failure and the clean edited output are retained,
with the applied Stop record and separate terminal notification, under
`final-shared-direct256` and `final-shared-interactive256` in the local
evidence directory.

The same direct performance was replayed four times on the same speakers
using the packaged sidecar's `--run-csound` command. This runs the captured
`performed.csd` through stock Csound outside Blue's project playback loop.
Three runs used `-b256 -B512` and one used `-b512 -B1024`. All four matched
the 751616 reference frames from the project run. The ordinary observer and
the three diagnostic runs recorded continuous device timestamps. Two further
diagnostic runs through the project at 256 frames also matched the captured
Master, including all five edits in the edited run. The earlier gap at frame
77056 remains unexplained. Raw stock runs were retained on the reference Mac.

Two diagnostic runs also sent the exact captured `performed.csd` through
the same packaged native project performance loop without Electron. Both
256- and 512-frame runs matched the first 751616 frames with zero missed
deadlines and zero overloads across 2936 and 1468 callbacks for that
segment. The extended 847616-frame score matched through the measured stock
close fade. See `project-hvADIh` and `project-pwcB1e` in that diagnostic
directory. The original project dropout remains part of the verdict.

Four further diagnostic runs exercised the same unedited Shared Render on
Play project at `-b256 -B512`. Three runs with producer and stock AuHAL
pacing observations matched the full physical output. A fourth run also
sampled the sidecar's stack and inserted nine zero-filled output buffers.
Those nine callbacks met their own deadlines. Every other frame in the
aligned performance matched the native master exactly.
Six consecutive buffers beginning at native frame 368128 overlapped one
stock `rtplay_` wait that requested 100 µs and returned after 43.31 ms.
The native Perform call took 45.05 ms, including 44.99 ms in measured stock
sleeps. It used 0.089 ms of thread CPU.
The shared playback boundary took 0.001 ms and the post-Perform work took
0.011 ms. Earlier zero buffers at frames 158208, 158464 and 171776 coincided
with low-CPU stalls inside Csound without a recorded pacing sleep at those
callbacks. The matched producer's aggregate stack samples predominantly
showed stock `rtplay_` sleeping. Each run matched independent stock replay
through its recorded terminal frame, including all 751104 native frames in
the sampled run. The sampled gaps confirm that the stock output wait can
starve audio in this setup. The trace cannot separate a sleeping thread from
a runnable thread waiting to be scheduled, and it does not attribute the
original unsampled gap at frame 77056. A per-thread scheduler trace aligned
to an unsampled gap would distinguish sleep, runnable delay and lock wait.
Raw traces, sample reports and replay comparisons were retained on the reference Mac.

A subsequent 12-second System Trace targeted only the Blue Engine process.
All 752,768 physical output frames matched the native Master and stock replay.
All 2,941 callbacks met their deadlines. This run had no silent buffer to
correlate with scheduler activity.

#### Packaged Shared Always On and standalone profiles

The same `b7ed8422…` sidecar ran on an Apple M3 Pro with stock double Csound
7.0 `1a2665f95`, using CoreAudio device 109. The local `Blue.app` bundle
archive SHA-256 was
`464b44729f23826089aae3bf91f017b66aa3af19086d19ca60c2b70db1a5e6fa`.
These first pairs ran direct first, with the same Csound options and ordinary
CoreAudio observer on both sides. The selected callback sizes were 256 and
512 frames. All listed outputs matched stock PCM through actual engine close
and recorded zero missed deadlines, overloads, physical gaps and timestamp gaps.

| Playback | Callback frames | Native frames, direct / edited | Core CPU, direct / edited | AUHAL p99 / worst, direct and edited |
| --- | ---: | ---: | ---: | --- |
| Shared Always On | 256 | 752896 / 751872 | 4.945% / 5.725% | 9.9 / 204.2 µs and 9.9 / 43.3 µs |
| Shared Always On | 512 | 754176 / 754176 | 4.683% / 5.490% | 25.6 / 179.2 µs and 25.6 / 212.4 µs |
| Standalone Clips | 512 | 750592 / 750720 | 5.124% / 5.546% | 41.9 / 117.4 µs and 41.8 / 88.3 µs |
| Whole-CSD Score | 256 | Edited 768064 | Edited 6.408% | Edited 10.8 / 173.0 µs |

Shared Always On was ready with transport stopped before each Play. Bass Fill
joined exactly 96000 frames after the native Play receipt in all four runs.
Native Stop returned the project to parked, and Audio Off closed the device.
The edited stock comparisons first differed without **Cold crossfeed** at
242688 and 244224, respectively. The independent 512-frame parked trial
applied a Move across the send at frame 15360. Play started at 18432 and
Bass Fill joined at 114432 on that same engine. Its 485888 captured frames
matched the independent stock chain with the already adopted placement.
The old placement first differed at frame 20556. Native preparation to
applied receipts ranged from one to nine control blocks in these Shared
measurements. That interval includes the handoff from Prepare to Publish.

With Always On requested, the ordinary whole-CSD and standalone Clips runs
reported Shared unavailable and its audio readiness Off throughout playback.
These execution paths opened the device on Play or Launch. The measurements
therefore cover their ordinary per-performance lifetimes. Standalone Bass
Fill launched at frame 0 in both runs. Omitting the new effect changed the
first sample at its applied frame 180736 in Clips and 143616 in Score.

After the standalone Clips automation-clock fix in `17e577e4b`, a fresh
48 kHz, 256-frame Mac speaker pair ran the edited mixer first. All 803,072
edited frames and 802,560 baseline frames matched their independent stock
renders and the device capture. All 6,272 callbacks met their deadlines,
with zero timestamp gaps and underruns. Steady performing-thread CPU was
4.72% of one core with the five edits and 4.16% in the baseline.

The first **Cold crossfeed** Add took 945 ms from request to prepared in that
pair. A separate instrumented run measured 18.4 ms, including 10.8 ms for
native slot cleanup and 5.3 ms for Csound compilation. Both additions took
effect 256 frames after the prepared receipt's frame. That interval includes
the application's Publish request. In both stock comparisons, omitting the
effect first changed the output at its applied frame. The longer preparation
remains unexplained. The raw measurements and replays were retained on the reference Mac.

A Shared Render on Play repeat with packaged build `38e79258f` matched
stock and the 256-frame speaker output for 753,664 baseline frames and
753,152 edited frames. All 5,886 callbacks met their deadlines with zero
underruns or timestamp gaps. Steady CPU rose from 4.61% to 5.18% of one
core. Bass Fill joined Score at beat 4 in both runs. The first Add took
227 ms to prepare, and omitting it first changed the output at its applied
frame of 247,040.

The local verifier’s `measurements.json` records the WAV hashes and physical timing. The raw trials are under the
corresponding profile, buffer and `pair-1` directories with native source and
Stop frames, thread CPU windows and ownership evidence. The additional
pre-Play Move is under `shared-alwaysOn/512/parked-move`.
The Mac verdict is **failed** because Shared Render on Play inserted a
256-frame silent buffer in the direct trial described above. The Always On,
standalone Clips and Score trial sets are incomplete against the prescribed
alternating matrix. T038 also still requires physical Windows and Linux results.

#### Round 1 diagnostics after `add04245b`

The original 48 kHz Shared Render on Play failure remains open. Removing
the 256 silent frames at native frame 77,056 explains the entire difference
between the device capture and the native Master, including the verified
stock close fade. The callback met its deadline. The capture predates
default device-thread elevation in `c230cb85c`. T038 and Spec 132 T085
still need a reproduction with simultaneous device and producer evidence.

On stock double Csound 7.1 `af9c7fcbb`, two 44.1 kHz diagnostic runs
matched the independent disk render over 534,592 stereo frames. A
deliberately lengthened AuHAL wait in the second run produced two silent
callbacks at device frames 128,512 and 129,024 despite clean callback
timing and overload counters. The raw PCM comparison identified the gap.

In a separate null-output test on stock double Csound 7.0 `67fc4649e`,
the slowest first cold Add took 242.165 ms to prepare. The synchronous
Csound call accounted for 239.954 ms elapsed and 2.964 ms of caller CPU.
Stack samples captured the fixed and routing preparation paths waiting
for the Csound API mutex during publication. The earlier 945 ms and
227 ms physical timing observations lack corresponding measurements.
