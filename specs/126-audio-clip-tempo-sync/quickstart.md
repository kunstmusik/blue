# Quickstart — AudioClip import and tempo sync

This is the acceptance procedure for implementation. Planning-time Csound probes are recorded in [research](research.md). Use the [playback contract](contracts/playback.md) for window and preparation rules.

## Setup

Use a development build of this worktree, its pinned pnpm, a stock Csound 7 installation and a Clips-capable Blue Engine. From the repository root run the following after the corresponding code and tests exist. The fixture command writes original synthetic audio in a temporary directory and prints the path. It produces a two-second four-beat mono 440 Hz phrase, a phase-continuous tone, a drum/transient pattern and a longer asymmetric 44.1 kHz stereo file with distinctive sounds before, inside and after seconds 6–8.

```sh
pnpm install --frozen-lockfile
pnpm --filter @blue/data build
pnpm --filter @blue/engine-client build
node scripts/generate-audio-clip-sync-fixtures.mjs
pnpm --filter @blue/app dev
```

## 1. Fit audio on Score with zero scenes (US1)

1. Create a project with a Score Track, no scenes, zero render tail and a constant 90 BPM. Leave Clips closed. Drop the 120 BPM four-beat recording onto the timeline. Focus it, press Shift+F10 and choose **Fit to Beats…**. Tab to **Beats**, type 4 and press Enter. Check **Sync**, the beat ruler, source boundaries, fades and original file reference. Use the native **Edit > Undo** to restore Original. Tab to **BPM**, type 120 and invoke **File > Save** while the field stays focused. Reopen the file, confirm the fit, and check that Save and Save As each settle one labeled edit.
2. From beat zero play, render to WAV and export a CSD. Close Blue and run the exported file with its original media available and the app’s private cache unavailable. For example, in the export directory run `csound -W -s -o check.wav exported.csd`. Expect four beats in 2.667 s, 440 Hz within 10 cents, and the phrase endpoint within 2 ms. At 150 BPM expect 1.600 s. At Original speed an unclipped two-second file still reads at its recorded pitch/rate.
3. On the stereo fixture fit seconds 6–8 to four beats. Test a timeline item beginning at a nonzero beat and start both Play and disk render at its midpoint. Identify the second phrase by its distinct frequencies/levels. The post-excerpt sentinel must be inaudible. Test original/synced left and right trims, slip and whole-item move, a 120 BPM native left trim of one beat (0.5 source seconds), and a fade whose phase is audible on seek. Undo/Redo each committed edit.
4. Add a tempo step just before the clip, at its start and at its exclusive end. Each steady audible span works. Put an unequal step or a crossing ramp inside it. The diagnostic identifies the item and leaves an existing output intact. Seek into a constant tail after a change. Repeat with effective Global Score tempo and with an unplaced or missing bin unrelated to the timeline.

## 2. Import audio straight into a bin (US2)

Use an empty, Stop and occupied bin. Import via File Manager, an OS file and the focused bin’s file picker. Each successful import creates one native One-shot and zero timeline items. Test both managed-copy and external-reference policies. Undo and redo restore the precise previous occupant, target ID, media and dirty state. Repeat the picker and editor using the keyboard in a detached window. Try cancellation, multiselect, unreadable/unsupported media, a changed destination, and two simultaneous imports of the same managed file. The losing operation cannot remove an adopted recording.

Open the bin editor in docked Clips and again from detached Clips. Float the Score Object Editor to exercise its independent window. Tab to **Beats** or **BPM**, type the calibration and press Enter or Tab. During a second edit invoke native Save As while the input remains focused. Check the reopened fit and edit history. Use **Original**, **Sync** and **Re-Pitch**, try **Set Downbeat** from the waveform cursor, and switch between **One-shot** and **Loop**. Native Undo/Redo must restore the setting, bin ID, saved-state indicator and fit.

For both owners, fit a three-second excerpt with a silent leader and unequal stereo tones. Edit Gain, Pitch, Detune, Reverse, Invert Polarity and Channel Mode in separate history steps. Verify Re-Pitch duration and its pitch multiplier at a different project BPM, then return to Sync and confirm that stored Pitch and Detune apply again. Normalize a selection starting on a non-overview boundary after a louder transient and check the gain against the selected channel mix. Try a silent range and a replacement too short for the authored excerpt. Confirm both reject without a project edit. Use the native menu to Undo while dragging a source edge, then release the pointer and confirm Redo remains available.

## 3. Launch, transfer and place synced audio (US3)

Combine a one-bar drum Loop, four-bar bass and one-shot cymbal on three Tracks at fixed tempo. Check Trigger from Start, Legato from Clip and Legato from Project using beat-specific sounds. Compare a halfway entry and 32 wraps against the timeline at the same BPM. Edit the active loop, Undo/Redo before preparation completes, stop while preparing and switch projects. Observe stable outgoing audio, the first eligible prepared wrap, and no stale voice or edit. Verify that a live prepare can coexist with a user disk render.

Copy the drum clip between Score and Clips, duplicate it, reopen and relink its source. Place a full scene and a zero-fade two-beat prefix of a four-beat synced excerpt. The prefix plays the original first two beats at its existing rate. A faded partial or colliding placement produces zero insertions. Use Score and Clips sources with equal relative names in different media roots after Save As. Confirm owner-specific waveforms and audible files.

## Audio qualification and evidence

Measure musical boundaries in rendered samples, excluding explicit project tail. Compare against absolute beat-derived sample positions to within 2 ms including after 32 passes. Measure 440 Hz over the sustained body by estimating zero-crossing periods. For stereo use distinct per-channel tones and levels, a correlated in-phase pair and an opposite-polarity pair. Verify order/polarity, level ratio within 1 dB and relative transient position within one output sample. Compare direct Score, standalone CSD and a launcher recording at 44.1/48 kHz. Keep the original source checksum.

For the phase-continuous tone, measure the largest adjacent-sample jump within 2 ms on either side of each seam. It must be at most twice the native reference tone’s maximum adjacent step. For a sustained-tone seam, also require each 5 ms window straddling the seam to retain at least half the steady-state RMS. Inspect isolated drum attacks and listen to a pitched phrase and a stereo excerpt for added clicks, dropped attacks, channel swaps and audible pitch shifts. Compare a cropped/legato entry to the reference phase. Record source, builds, hardware/output settings, calculated bounds, raw readings and listening disposition. These are audio-signal correctness checks, independent of wall-clock test speed.

## Regression commands

```sh
pnpm --filter @blue/data test
pnpm --filter @blue/data docs:api
pnpm --filter @blue/app test
pnpm --filter @blue/app run test:browser src/renderer/browser/clips-panel.browser.test.tsx src/renderer/browser/waveform-canvas.browser.test.tsx
pnpm --filter @blue/app exec tsc -p tsconfig.host-tests.json
pnpm --filter @blue/app typecheck:renderer
pnpm --filter @blue/app build:main
pnpm --filter @blue/app build:preload
pnpm --filter @blue/app build:renderer
pnpm test
pnpm lint
git diff --check
```

Run the native tests in each configured build directory, for example `ctest --test-dir native/blue-engine/build-darwin-arm64-release -R 'CsoundIntegrationTests|RuntimeScore' --output-on-failure`. Retain Windows and Linux results alongside macOS checks and identify any actual-Csound test skipped for a missing runtime. Exercise a built app at normal size in docked and detached windows. If measuring preparation wall time or system load, use the separate [opt-in performance procedure](../../docs/performance-testing.md). Record measured outcomes here during implementation.

## Implementation evidence

### Score and portable export

The macOS arm64 development build opened Fit to Beats from the keyboard on a
selected timeline item with zero scenes. Entering 120 in Source BPM produced
a four-beat selection and displayed the waveform. An actual Generate CSD to
File export from this project was rendered after the app closed. Stock Linux
Csound measured 128,000 frames at 48 kHz and 440.000 Hz in both channels.
Save retained the original
file and bounded timing. The native Edit menu Undo returned to Original speed
and Redo restored the fit. The saved project and normal-size screenshot were
retained under `/private/tmp/blue-126-csound.NeLRhwdg/profile-DETvyX`.

Official stock Csound 7.0.0 x86-64 in a Debian container independently opened
the generated Score and disk CSDs using only their original recordings. There
was no Blue installation or prepared-media directory available in that
container. Rendered Score and disk PCM matched across eight cases. Source
paths with spaces, accented characters, literal double quotes and a dollar
sign opened successfully.

| Case | Outcome |
| --- | --- |
| Four recorded beats, 90 BPM | 128,000 audible frames at 48 kHz, 2.666667 s. Pitch 440.001 Hz. |
| Four recorded beats, 150 BPM | 76,800 audible frames at 48 kHz, 1.600000 s. Pitch 440.001 Hz. |
| Asymmetric stereo, source seconds 6–8 | 440.003/659.993 Hz followed by 550.001/769.997 Hz. Level-ratio difference below 0.01 dB. Midpoint seek began with 550.002/769.997 Hz. |
| Global Score tempo changed from 150 to 90 BPM before a halfway seek | The elapsed phase was 0.8 s on a 1.4 s fade. Measured RMS ratio 0.643 at 0.1 s matched the expected fade level. |
| 33 phase-continuous Score passes, 44.1 kHz | Final musical boundary 88.000 s. Across 32 seams the largest step was 0.015503 and the minimum 5 ms RMS was 62.9% of steady level. |
| Same Score passes, 48 kHz | Largest seam step 0.014252. Minimum 5 ms RMS 72.0% of steady level. |

The real fixtures and generated output were retained under
`/private/tmp/blue-126-csound.NeLRhwdg/guarded`. Focused tests cover a step at
either window edge, equal points, ramps crossing the audible span, native
left trim at beat four and 120 BPM, loss of source media and preservation of
an existing disk export when Csound aborts after opening its staging output.

### Bin import and owner-specific media

The main-process and Chromium suites exercised picker, File Manager and
operating-system drop requests, including empty, Stop and occupied targets.
They covered references, managed files, preservation after Undo and Redo,
cancellation and stale targets, and two imports competing to adopt the same
media. The picker and successful editor opening passed in docked and detached
browser hosts. In the built docked app, a controlled native picker cancelled
once and then supplied an actual WAV. The public import replaced Stop, the
keyboard Fit switched it to Sync, and undo/redo restored Stop and the same
original file. The saved project contained one One-shot and zero timeline
items. Its profile was kept under
`/private/tmp/blue-126-csound.NeLRhwdg/picker-F0QJ3o`. The built app also passed
this flow after floating the Clips panel in a separate OS window, with the
native picker bound to that window. The saved project and detached screenshot
are in `/private/tmp/blue-126-csound.NeLRhwdg/picker-gt7T1F`.

A Save As test used two recordings of the same relative name.
The Score received the mono 44.1 kHz recording and Clips received the stereo
48 kHz recording, with distinct owner-bound media identities. The obsolete
waveform response was discarded. WAV and AIFF fixtures with a 72 KiB metadata chunk before
the audio payload passed playback and export preflight. Truncating the sample
payload rejected both fixtures.

### Native prepared playback and placement

The one-shot Blue Engine worker prepared four real, bounded float WAVs at
44.1 and 48 kHz. For each, the Clip reader received the verified private path,
zero output-file seek origin, and the expected duration. The real same-source
Score render agreed with the dry PCM to within 2% normalized residual over
the sustained interior. The two actual Csound worker operations shared the
same engine service and completed concurrently without cross-cancellation.
These WAVs and their original recordings were
retained under `/private/tmp/blue-126-real-prepared-pcm`. To reproduce the
native reader test against the same files:

```sh
BLUE_PREPARED_CLIP_PCM_ROOT=/private/tmp/blue-126-real-prepared-pcm \
  pnpm --filter @blue/app test src/main/clip-playback-sync.integration.test.ts
BLUE_PREPARED_CLIP_PCM_ROOT=/private/tmp/blue-126-real-prepared-pcm \
  ctest --test-dir native/blue-engine/build-darwin-arm64-release \
    -R RuntimeScoreClipsCsoundIntegrationTests --output-on-failure
```

The native test used these prepared files for 48/32 wraps and multiple Tracks.
Worst onset deviation was 62 frames, the largest stereo seam step was
1.000 times the steady native step, and minimum 5 ms seam RMS was 70.8% of
steady. The real Electron launcher used a test output tap at 44.1 kHz and
150 BPM. At project bar three, all three modes began within two samples of
3.200 s. The measured source frequencies were 220.003/330.000 Hz for Trigger
from Start, 330.000/495.002 Hz for Legato from Clip, and 440.001/660.004 Hz for
Legato from Project. Another Electron recording captured 32 wraps of a
0.1-second stereo Loop. Its largest seam step was 0.015503, or 0.998 times
steady, and minimum 5 ms seam RMS on both channels was 69.46%. The capture
files were retained in `/private/tmp/blue-126-csound.NeLRhwdg/capture-wMUHkx`.

The hot-edit tests verify source preparation failure retains the old cycle;
a successful ratio change keeps the existing reader and instance; superseded
work is cancelled; and leased files are released after process exit. Whole
and zero-fade partial placements preserve the original path and BPM. The
tested two-beat prefix changes the exclusive source end from 8 s to 7 s while
keeping source start at 6 s and calibration at 120 BPM. The history test
covers an independent copy, save/reopen, Undo and Redo. A partial that would
change a fade is blocked before insertion.

A two-second Original-speed clip placed at beat 8 after a 60 to 120 BPM
step ends at beat 12. The preview and canonical history commit both rejected
the full scene when another item began at beat 11. The adjoining placement
committed, undid and redid as one edit. Across the tempo change, generated
Score events agreed with repeat intervals 3–6, 6–10 and the 10–12 prefix.
Their output lengths were 2 s, 2 s and 1 s respectively. A separate placement
used the Global Score tempo statement when the project tempo map was disabled.

The two-Track fallback regression cancelled a superseded edit after one
Track finished preparing and while the other Track was still in flight. No
replacement was sent. The completed unpublished file was released at once.
A separate test rejected a publish after its revision could have reached
the sidecar. That file stayed leased until the owning readers closed.

The shared source waveform marks both fade extents. In the built macOS app
with a 90 BPM Global Score and the project tempo map disabled, a 120 BPM fit
of source seconds 0.25–1.75 displayed ranges 0.25–0.3625 and 1.5625–1.75 s.
Switching the same clip to Original speed moved the ranges to 0.25–0.4 and
1.5–1.75 s. The numeric lengths remained 0.15 and 0.25 output seconds.
History tests cover Score and bin Fit and fade edits using the same effective
clock, including a rejected overlap, an exact valid envelope and Undo/Redo.
For a legacy 2-beat Score event at the same tempo, the audio ends at 1.333 s
while the historical fade-out starts at 1.500 s. The waveform shows only the
audible fade-in after Undo from a first fit. Screenshots of the bounded
example are in `/private/tmp/blue-126-csound.NeLRhwdg/fade-gui-IlSScC`. The
legacy Undo screenshot is in `/private/tmp/blue-126-csound.NeLRhwdg/fade-gui-o59V3e`.

### Direct Track outputs

Stock Linux Csound rendered six real direct-routing cases, including mono,
opposite-polarity stereo, standard Score, disk export and a numeric launcher
legato entry with the mixer disabled. The legacy stereo source retained a
left/right correlation of −1.000 in all four mixer and panning combinations.
Previously the mixer-disabled panned case failed at compile time and the
unpanned case duplicated the left channel. Fifty focused macOS tests passed.

### Timeline playback clock

With Global Score at 120 BPM and the project tempo map disabled, the built
Electron app displayed a two-second Original clip from beat 8 through beat
12. At 100 pixels per beat the bar was 400 px wide, and its 0.25 s fade handle
was 50 px from its start. A further 50 px drag saved 0.50 output seconds.
Undo restored 0.25 s and Redo restored 0.50 s. The same project snapshot
reported a four-beat bin and verified source-aware left and right edge limits.
The waveform test maps peaks through elapsed time at each Score beat.
The legacy Score bar also clips the historical fade curve to the real
output gate and file end. At 90 BPM the two-beat note with a 0.5-second
fade-out displays no trailing wedge. With a one-second fade-out, the overlay
shows the first third of the authored curve up to the 1.333-second gate.
The existing fade handles retain the original editable values.
A real Score Fit and Undo hid the inaudible fade in both the timeline bar
and shared editor while keeping its timeline handle reachable. The final
legacy screenshot is in `/private/tmp/blue-126-csound.NeLRhwdg/fade-gui-V68gVh`.

### Unicode originals on stock Windows Csound

Hosted Windows job 145542006227 rendered a clean Score export of
`Töm $1 Room.wav` using the unchanged stereo recording. The measured left
and right tones were 440 and 660 Hz. Adding a silent `TÃ¶m $1 Room.wav`
beside it left the decoded output samples identical. A separate literal
UTF-8 GEN01 probe failed on that installation. The export carries the
original UTF-8 filename and selects the verified Windows spelling only on
Win32. macOS also rendered an export carrying an unusable Windows spelling
and produced the same PCM as the ordinary UTF-8 export.

Stock GEN01 accepts up to 511 filename bytes for the original recording.
Score preflight diagnoses an unrepresentable path before writing an export.
Private preparation can use a relative temporary spelling and passed with
an original path longer than the Score limit. Its cache
revision includes the selected sample bytes, so equal-length edits with
unchanged filesystem metadata produce a separate preparation. The sparse
one-GiB fixture verified that a small excerpt needs only 56 bytes of reads,
including the container headers.

### Shared editor and processed playback

The native macOS checkout exercised the shared AudioClip editor from Score
with zero scenes and from docked and detached Clips. Focus and Tab without
an edit left Original timing and history intact. Cancelled and untouched
fades retained 0.123456 s and 0.234567 s in XML. Undo during a source-end
drag restored the previous 0.5 s source start and kept Redo available.
Numeric fades rejected overlap in both directions. An exact boundary was
accepted in one edit. Native File Save wrote a focused 129 BPM draft to
the Score project and to an independently floating bin editor, including
the visible calibration and saved checkpoint. The floating editor also
saved focused gain and Save As carried a focused BPM draft to the new file.
Native Undo/Redo updated the menu labels and restored the saved state.
Undo while a committed Duration field was still focused restored its
canonical display before Tab. Keyboard and pointer source-start trims agreed with
the numeric trim, leaving three seconds of a four-second native recording
when the start moved to one second.

A non-aligned quarter-peak excerpt produced +12.04 dB of Normalize gain in
both hosts. The same fixture placed a louder sample just before the selection.
A short replacement left the whole source range and fit intact. A newer
relink remained authoritative after the older picker completed. Picker and
drop errors appeared in the initiating host without editing the bin.
The beat ruler kept its whole-beat positions at full view and a panned,
deep zoom of a 32,768-beat fit, with fewer than 20 labels at 863 pixels.

Stock macOS Csound rendered the retained Clip processing settings. A full
reversed two-tone clip played 720 Hz then 240 Hz, and its one-beat scene
prefix played 720 Hz. A longer Original file-loop gate repeated the reversed
two-tone order at its native period. A non-looping processed clip went
silent at EOF. Native launcher captures covered gain, inversion, stereo
swap, transpose, detune, Re-Pitch, reverse, and both file-loop states.
Portable CLI and Electron exports verified selected table bounds and original
source paths. The qualified local platform was macOS arm64. The CLI's
Windows path cases used synthetic paths.

### Workspace and platform checks

The macOS arm64 convergence pass passed `pnpm test` with the native and
stock Csound gates enabled. Vitest reported 7,157 app, 3,562 data, 103
engine-client and 52 CLI tests passed. The 27 platform or opt-in skips are
separate from the passing required Csound 7 acoustic runs. CTest passed 18
normal native tests, and the explicit stock runtime run passed all eight Csound
integration tests.
Chromium passed 60 focused Clips and waveform tests. The renderer and host
type checks, renderer/main/preload builds, strict API docs, lint and
whitespace checks passed. Lint reported 124 warnings and zero errors.

Hosted acoustic run 47477278204 passed on macOS arm64, Linux x86-64 and
Windows x86-64 with pinned Csound 7.0.0, including prepared stereo playback
at both sample rates. A subsequent Windows export job passed the independent
Unicode original check. Its separate legacy routing fixtures exposed a
Windows separator error in their test manifest. The corrected fixtures retain
the same stock playback assertions.

Two ordinary Windows PR runs exceeded the five-second test timeout in
existing malformed URL subprocess cases. The four parameterized cases
use a Windows-only subprocess deadline and test timeout.

Three Windows CLI subprocess checks subsequently took between 5.1 and
6.8 s on the shared runner. The real External command, CLI host and
binary smoke suites now have a 20 s Windows default. Their longer
per-case deadlines still apply. They run the real processes and assert
the compiled score, diagnostic text and temporary-file cleanup. All 65
CLI tests passed locally with the pinned stock Csound 7.0.0 release.

### Command-line Score export

From a different working directory, `blue-cli compile` exported all eight
combinations of disk or realtime, panning enabled or disabled, and 90 or
150 BPM. The zero-scene project referenced an accented relative WAV path
with a 72 KiB ancillary chunk before its audio format. Official stock Linux
Csound 7.0.0 rendered with the original recording mounted read-only. The
output measured 128,000 frames at 90 BPM and 76,800 at 150 BPM, both at
48 kHz and 440.0000 Hz. The disk and realtime versions matched sample for
sample at each tempo and routing setting.

The macOS CLI suite passed 61 tests with stock Csound required. The new
cases also rendered a bounded Original-speed AIFF with a large ancillary
chunk, preserved a previous output after a truncated source or an invalid
second excerpt of the same recording, and protected a hard-linked original
from CSD overwrite. A truncated decoy sat on the lexical POSIX path while
the valid recording was reached through a symlink and its physical parent.
Both the absolute and project-relative spellings exported that original,
and stock Csound played the expected asymmetric stereo tones. Workbench
preflight resolved both spellings to the same media layout.

The rebuilt CLI and Electron main bundles both contain the shared MIT
Windows filename resolver. The acoustic workflow runs the built CLI
against stock Csound on each platform. Its Windows check introduces the
silent mojibake sibling and compares the resulting PCM with the clean
render to verify original-file identity.

Score and Clips waveform regression tests replace a recording with a
different same-size recording while keeping its observed timestamps
identical. Both owners reject stale reads and accept a fresh metadata
identity. Metadata lookup checks the WAV/AIFF layout and at most 4 KiB
from each end. Reading the waveform checks those observations against
the bytes it returns. Both owners also resolve the physical recording
through either spelling of the symlink-parent path.

The final local workspace run with native and stock Csound gates passed
7,159 app, 3,562 data, 103 engine-client, 61 CLI, 18 native and 160
repository script tests. Chromium passed 60 Clips and waveform cases.
All six separately run Csound correctness cases passed with prepared
PCM and the arm64 Csound 7.0 framework (double samples, commit
`1a2665f95a96996a24049d18a6bc7e8a24914693`). Builds, host type checks and
workflow validation passed. Workspace lint found 124 warnings and no errors.

### Repeated table reads and executable staging

On macOS arm64, stock Csound 7 rendered both complete traversals of a
48 kHz recording reversed over a four-second Score gate. The original
export peaked at 5,793 PCM counts on the first pass and saturated at full
scale on the second. The shared reader now calculates its interpolation
weight from the wrapped or clamped frame. The two traversals and a
separate render beginning 2.375 s into the gate matched the reversed
source within two int16 counts after the mono panning gain. A half-frame
probe checked both stereo channels in both playback directions, starting
past a native period and interpolating between the last and first frames.
A separate non-looping probe checked positions before and after the
selected frames. Both probes matched within one int16 count. The dry
preparation recipe revision changed so older cached output can be replaced.

An independent built CLI export of a Unicode stereo WAV matched all
384,000 float samples across two reverse traversals from a 12,001-frame
source offset. Each pass had a maximum absolute PCM error below 0.000001.
All 11 stock CLI audio integration cases and 30 stock data cases passed.

The native staging regression now checks both file versions and temporary
file cleanup on every platform. It checks executable permissions on POSIX
and fresh-inode replacement on macOS. The macOS arm64 run passed. Hosted
CI exercises the same test under the other supported platforms.

### Reversed Duration and unpanned mono rendering

In the rebuilt macOS app, Score and independently floating Clips editors
agreed with shared Properties. Changing the Duration of a reversed
0.5–3.5 s Original clip to one second kept seconds 2.5–3.5. Undo restored
the original bounds. Extending a reversed 2–3.5 s Sync excerpt calibrated
at 120 BPM to six beats produced seconds 0.5–3.5. Focused tests covered
Re-Pitch, an invalid extension past zero, the exact source-zero boundary,
and an Original Duration entered to eight decimal places. Project history
and XML reopen preserved the source bounds, media reference and typed
duration in both owners.

Stock macOS Csound exercised native, gain-processed, bounded Original,
Reverse, Sync and Re-Pitch mono playback through both standard Score and
disk generation with stereo outputs and mixer/panning disabled. A fresh
disk CLI export and a realtime CLI export of the reported reverse loop
each reproduced two traversals of the source PCM exactly on the left,
with a peak of 8,192 PCM counts and a silent right channel. The local
stock CLI suite passed all 65 tests. The new cases use native paths for
subprocesses and verified path encoding for Csound. The Windows audit
found no additional platform-specific assumptions in these cases.

### AudioClip Properties and saved color recovery

The current model reopened recordings in Score and Clips saved by the
prior Properties writer with red ARGB as unsigned decimal `4293870660`.
Resaving recovered the same color as signed decimal `-1096636`. The
same class-local rule worked for migrated Java Audio Layers and
standalone clipboard AudioClips. Tests cover signed and unsigned
boundaries, independent copies and rejected malformed values.
[XML compatibility](contracts/project-xml.md#background-color) · [Writer provenance](research.md)

The rebuilt app saved focused Name edits in Score and floating Clips.
Escape followed by Tab preserved the committed text. The docked and
detached browser tests verified the native save barrier for Name,
including Save As and discarding a pending name on a new selection.
Canonical history tests reopened the saved project and verified one
**Rename Audio Clip** entry, stable identity and a clean saved checkpoint
restored by Redo.

A continuous Hue drag in Score and floating Clips made one
**Change Audio Clip Color** entry. Undo restored the exact red preset,
Redo restored the selected color, and Escape during a drag left both
the color and history cursor intact. The browser cases also exercised
preset, hex and keyboard commits, saving a pending valid color, and
cancelling before a competing Undo or target change. The Name field
showed the replayed canonical value while the history barrier was still
held. The combined Clips and project history browser run passed 66 cases.

In the built app, native Save wrote the focused hex value `#123456` and
Save As wrote `#654321` in both hosts. Invoking Undo while the pointer
was still down on Hue discarded that preview and restored `#123456`.
Releasing the pointer preserved the Redo entry. Redo restored `#654321`
and the clean Save As checkpoint.

A separate built-app pass exercised 35 operations in Score with zero
scenes and 35 in floating Clips. In each host, 28 edits produced one
labeled history entry and restored the expected project data through
Undo and Redo. The other seven operations, including cancelled drags,
invalid input and waveform navigation, left history intact. During a
running 0.1 s Loop, the edited gain measured −12 dB for seven consecutive
cycles and native Undo restored the original level.

The macOS workspace run with stock Csound required passed 7,238 app,
3,614 data, 65 CLI and 103 engine-client tests. It also passed all 18
native CTests, 39 native-script tests and 160 repository script tests.
The host and renderer typechecks, builds, strict API documentation, lint
and whitespace checks passed. The final Chromium run covered Clips,
waveforms and global project history, with 70 passes and two existing
skips. Lint reported 125 warnings and zero errors.

### Relink and move a project

In the built macOS app, a project opened as `BLUE PROJECT` on a
case-insensitive volume kept a replacement WAV relative to the actual
`Blue Project` folder. Score and floating Clips saved `media/new.wav`.
Native Undo restored the original reference and Redo restored the
replacement and excerpt. After the folder was moved and the project
reopened, both hosts read the same 192,000 stereo frames as the selected
file. Repeating the operation after Save As through the alternate folder
spelling produced the same WAV bytes. The test fixtures also check
Windows drive casing, short directory names and external files.

A second native Save As test used two different recordings named
`drum.wav`. The original bin reached its recording through a symbolic
link followed by `..`. Before the fix, opening the saved copy read the
other WAV. The rebuilt app read the intended WAV before and after Save
As, with SHA-256 prefix `a9ec13f2c2406b5e` in both cases. An automated
save/reopen test also restored the correct media when a dangling link
became available again.

### Hosted platform verification

Revision `165e33646` passed all 16 build and test checks, including
installer packaging on macOS arm64, Windows x64 and Linux x64. The
Windows workspace run covered managed relinking through a
folder alias, Save As, reopening the moved project and resolving the
recording for playback. On all three platforms, stock Csound 7.0.0
rendered the desktop export, the CLI export and the native Clips cases.
Chromium, npm consumer installs and the Debian, Fedora and Arch AppImage
checks also passed. [Desktop builds](https://github.com/kunstmusik/blue/actions/runs/47562717282) · [Stock Csound renders](https://github.com/kunstmusik/blue/actions/runs/47562717318) · [Chromium](https://github.com/kunstmusik/blue/actions/runs/47562717274) · [PR checks](https://github.com/kunstmusik/blue/pull/817/checks)

### Optional metering measurement

On the local macOS arm64 machine, the 64-strip metering benchmark exceeded
its 72.56 µs workload-overhead threshold on both revisions. With the same
Csound installation, the pre-feature revision `946594abc` measured 80.50 µs
and the rebuilt `b193f8096` measured 79.41 µs.

### Listening check

On December 5, 2026, the project owner listened to the 15.75-second stereo
comparison and reported that it sounded correct. Each 120 BPM original was
followed by its four-beat fit at 90 BPM. The check covered drum attacks
and clicks, the pitch of the sustained phrase, and the channel order of
the stereo excerpt.

The rebuilt Score and disk exports for each fixture reproduced the PCM
in the listening comparison sample for sample with stock Linux Csound
7.0.0. Each of the six renders contained 128,064 stereo frames at 48 kHz.
The PCM SHA-256 prefixes for both exports were `7a759befea0888d2`
(drums), `7141c09d18f0cc92` (pitched phrase) and `2ce5c41e7e6a70da`
(stereo excerpt).

### Blue 3.1 release fixes

The project-open relink regression exercises Track AudioClips, bin media and legacy Score AudioFiles with the same spelling. It verifies owner-specific resolution, one history action, Undo and Redo, and a retry after a queued Save As changes the project directory.

A four-minute stereo recording at 44.1 kHz streamed from its original file with gain, polarity and channel swap. The automated test compares the launcher reader at loop restart and legato entry with Score output, including mixer routing and clip fades, at project rates of 44.1 and 48 kHz. It checks the result against the source signal and verifies that the launcher acquires zero private-media leases. A separate native integration test exercises Csound voice scheduling with the prepared-audio fixtures.

The macOS Electron regression listed a WAV only in a detached File Manager, started its real row drag, and supplied a protected payload with an empty custom data value on drop. The baseline rejected the file. The fixed build imported it into a docked bin and a second floating window. Focused browser and editor tests also cover malformed and expired drags and the visible portion of nonlinear fades at normal zoom, after zooming, on reverse playback and at a truncated source boundary. The workspace test and lint commands passed locally.

The acoustic workflow builds Blue Engine before exercising its direct and prepared readers. It uses a Unicode directory and filename, and on Windows places a silent recording at the spelling that a code-page mismatch would select. Compare the launcher output against both the app's Blue Engine Score render and an exported Score run by the standalone stock Csound executable. Run at 44.1 and 48 kHz. The native Clips integration then consumes the retained dry recordings to check voice scheduling.
