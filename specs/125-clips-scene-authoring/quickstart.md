# Quickstart — Verify Clips and scene authoring

Use this guide after implementation. Work on disposable copies of projects. A cold checkout requires the toolchain and workspace prerequisites in the repository README. The authoring flows below run with the audio engine stopped.

## Closure verification

Verified on macOS arm64 on 2026-12-04 through implementation commit `534d2cf81`. The workspace tests and lint passed, along with all 51 Clips Chromium tests, the host-test typecheck and the Electron main, preload and renderer builds. All six native Runtime Score test suites passed, including both stock Csound integration suites.

In the built app, the Track and Master meters responded to a looping PianoRoll. The three launch modes entered the expected bars of a file-backed clip on the same project downbeat. Sections 6–8 give the setup and measured results. Cross-platform build and packaging results are tracked on the pull request. [PR 817 checks](https://github.com/kunstmusik/blue/pull/817/checks)

## Automated validation

Run from the worktree root. Build dependencies before package consumers in a fresh installation.

```sh
pnpm install --frozen-lockfile
pnpm --filter @blue/data build
pnpm --filter @blue/engine-client build
pnpm --filter @blue/data test
pnpm --filter @blue/data docs:api
pnpm --filter @blue/app test
pnpm --filter @blue/app run test:browser src/renderer/browser/clips-panel.browser.test.tsx
pnpm --filter @blue/app exec tsc -p tsconfig.host-tests.json
pnpm --filter @blue/app build:main
pnpm --filter @blue/app build:preload
pnpm --filter @blue/app build:renderer
pnpm test
pnpm lint
git diff --check
```

Use the existing Chromium setup for browser tests. For desktop verification use `pnpm --filter @blue/app dev` in the configured development environment. The draft PR's `windows-x64` and `linux-x64` jobs exercise the supported filesystem and packaging paths. Exercise native file references with normal joins, spaces, Unicode, relative paths and synthetic Windows forms. Distinguish build/functional results from performance measurements.

## Local verification

Verified on macOS 27.0.1 (arm64) with the implementation applied to Blue revision
`e591fa133`. The Java compatibility reference was revision `3ca3f40579c48a023299a68130d8ab6b9e950974`.

| Check | Result |
| --- | --- |
| Workspace tests with `BLUE_REQUIRE_NATIVE_RENDER_TESTS=1`, `VITEST_MAX_WORKERS=6` and the repository's pinned vcpkg checkout | Passed after the convergence fixes. 3,511 data tests, 7,028 app tests and all 18 native engine CTest cases passed. |
| Data build and API docs, app host-test typecheck and main/preload/renderer builds, workspace lint and `git diff --check` | Passed. |
| Compatibility and project integration | Passed. Tests covered significant XML attribute whitespace, exact media names and cross-drive relocation, library-only dependencies including frozen clips, runtime startup and undo, and fractional placement boundaries. |
| Clips Chromium tests | All 15 passed on macOS and in the Linux x64 container. Covered source menus, main and detached keyboard copy, placement blockers and remedies, project switches, and a reopened 24-Track × 20-scene sparse grid. |
| Built Electron app | Opened a saved Clips project, revealed Clips from the native Window menu, created a scene, checked the named partial and empty-scene feedback, placed two full repeats into Score, used native Undo and Redo, and saved the project. |
| Offline manual | `pnpm --filter @blue/app manual:build` passed. The generated manual linked to Clips from the table of contents, Score and Blue Live. |
| Linux x64 source checks | In an emulated Debian 12.15 x86_64 container with Node 22.23.5, a frozen-lockfile install, the data and engine-client builds, 32 data tests and 129 app tests passed. Coverage included Clips XML, placement, audio access, Save As, project-library removal, and Score and Blue Live renderer tests. |

## Direct bin and Clips playback verification

The December 4 launcher checks ran on macOS arm64 with stock Csound 7. All 44 Chromium Clips scenarios passed, including keyboard and pointer authoring in docked and detached hosts, direct editor targeting, undo and cancellation. The data package's 3,524 passing tests included numeric PianoRoll and GenericScore events, library Instances, file offsets, fades and clip-local tempo conversion.

In the built Electron app, the native Window menu opened the Clips panel. The worktree's staged release engine started from a real scene click. Native status confirmed Drum and Bass in Verse, Bass and Fill after the second launch, and only Fill after Break. The rejected scene kept both earlier instances. A one-shot lit and cleared on completion. Global Stop and switching projects released the active performance. The Score clock, saved state and undo history stayed unchanged by playback.

With transport stopped, a body click added a Stop marker. Double-clicking it created a PianoRoll and one native Undo restored the marker. Right-clicking the same bin and choosing GenericScore created that type. Undoing both remaining edits returned the project to its clean state. The normal workspace suite passed, including 7,074 app tests. Workspace lint, host typechecking, app builds, the offline manual build and `git diff --check` passed.

The native audio tests measured both voices starting on the same sample frame, continuing loops, per-instance release and silence after release. The generated mixer rendered a file-backed clip with a non-ASCII filename, quotes, dollar sign, source offset and fades. Separate device checks opened CoreAudio at 44.1 and 48 kHz, stereo with a 64-sample block. All six Runtime Score CTest suites and 103 engine-client tests passed. Running the full native Debug CTest suite also reproduced two failures on both the feature build and its starting revision `450662c`, the stock Csound `sndinfo` utility check and the metering soak's timing threshold.

A saved four-beat PianoRoll with a 1.25-beat note drove a Track GenericInstrument using `vco2`, `linen:a` and `blueMixerOut`. With the stock engine on the silent realtime driver at 44.1 kHz, the master produced signal on both channels and measured zero in the remainder of the clip. The engine reported zero failed dispatches. In Electron, clicking the clip showed Play again at beat four. Launching the scene and stopping the clip from its bin preserved the saved checkpoint and undo history.

A four-beat PianoRoll loop with five notes drove a Track BlueSynthBuilder using `vco2`, `zdf2pole`, a named cutoff knob and `blueMixerOut`. On stock Csound, both master channels carried signal on two successive loop passes and returned to zero after Stop, with zero failed dispatches. Clearing the knob’s Object Name left `<CUTOFF>` unresolved in both the Clips and Blue Live orchestras. Csound reported the unexpected `<`. In the built Electron app, both the clip and scene played from the saved project with the named knob. Playback left the project clean and its undo history empty. A native overlap test checked the active count on the original instrument and verified that stopping a clip preserves an ordinary voice with identical fractional p1. A separate note delivered all 32,767 numeric fields to an instrument using local `setksmps`.

## Pull request verification

The PR matrix passed workspace tests, lint, installer builds and packaged-app smoke tests on
Windows x64, Linux x64 and macOS arm64 at revision `cd5729a753c30211dc65ec2c919876ef99726842`.
The Linux job also verified the direct and extracted AppImage runtime.
[Platform run](https://github.com/kunstmusik/blue/actions/runs/47198061994)

The same revision passed Chromium correctness (159 tests, four skipped), documentation
validation, isolated npm consumer tests on all three platforms, and direct and extracted
AppImage smoke tests on Debian, Arch and Fedora.
[Chromium](https://github.com/kunstmusik/blue/actions/runs/47198062136) ·
[Documentation](https://github.com/kunstmusik/blue/actions/runs/47198062152) ·
[npm](https://github.com/kunstmusik/blue/actions/runs/47198061992) ·
[AppImage](https://github.com/kunstmusik/blue/actions/runs/47198062031)

## Phase 8 regressions

The macOS checks covered carriage returns in saved XML text, exact filename ownership
when Clips and Score share a relative reference after Save As, both Windows root-relative
separator forms with synthetic paths, and missing `file:` URL relinking. The native
Windows job is tracked in the [draft PR checks](https://github.com/kunstmusik/blue/pull/817/checks).

Stock Csound 7 at revision `1a2665f95a96` read the complete quoted filename as
the fourth p-field and opened the WAV for the full placement, the zero-fade prefix,
and an ordinary Track render. Each event retained its file and render-window offsets
and its remaining p-fields. [Csound parameter fields](https://csound.com/manual/score/parameter-fields/)

Placement preview and commit rejected the one-ULP contained interval in both insertion
orders and retained decimal touching behavior. Score preparation and CSD export skipped
the missing dormant Scala file, and reported it when its Instance reached Score.
The bundled CLI and Blue Live trigger cases also exercised the render boundary.
All 17 Clips Chromium cases passed, including focus after project replacement in the main
and detached windows.

The workspace suite, lint, main/preload/renderer builds, host-test typecheck and
API documentation build passed. The workspace run passed 3,514 data, 7,037 app
and 34 CLI tests, plus all 18 native engine CTest cases.

## Phase 9 regressions

An ambiguous root Track group ID rejected both project replacement and group deletion.
The active document and undo history survived the rejected actions. An unambiguous
deletion removed only its own cells through undo and redo. Rename checks covered
XML-invalid controls and lone surrogates, along with save and reopen for valid names
containing a tab, ampersand or supplementary Unicode character.

An encoded-space `file:` URL retained its authored value in `.blue`. App and CLI
generation emitted a decoded filename with panning on and off. Stock Csound 7 at
revision `1a2665f95a96` opened the full placement and zero-fade prefix using that
filename, with the same score events and offsets as the native-path control.
[Node file URL conversion](https://nodejs.org/api/url.html#urlfileurltopathurl-options) ·
[Csound file input](https://csound.com/manual/opcodes/diskin2/)

The workspace suite passed with 3,516 data, 7,047 app, and 42 CLI tests and all
18 native engine CTest cases. Lint, host-test typecheck, the app builds, and
API documentation generation passed.

## Phase 10 regressions

App and CLI playback use the filename selected during header inspection. Stock Csound 7
at revision `1a2665f95a96` opened the slash, CR, and LF recordings for whole clips and
prefixes, from native paths and file URLs. A literal POSIX backslash can address a
different recording in Csound, so that spelling now produces a rename or relink
diagnostic. Synthetic Windows controls covered separator conversion. Placement and
save/reopen retained the authored paths and offsets. An absolute reference uses its own
file even when another recording exists under the project directory. Read-only CSD
inspection formats paths without opening samples.

An unnamed PianoRoll now identifies its source type in the unsupported-partial blocker.
It still saves with an empty name. All 23 Clips Chromium tests passed, covering focus
after deletion and inline Name feedback in docked and detached panels. Color and mode
remain editable for imported unnamed clips.

The workspace suite passed with 3,518 data, 7,057 app, and 52 CLI tests and all
18 native engine CTest cases. Lint, host-test typecheck, app builds, and API
documentation generation passed.

## Phase 11 regressions

Stock Csound 7 (`1a2665f95a96`) expanded the unescaped `$Take` inside the quoted
score filename. Java's AudioLayer at `3ca3f405` quotes this field directly.
Blue now escapes the dollar sign in p4. After save and reopen, the regression
renders `Kick $Take.wav` from both a native path and a file URL, with panning
on and off. It checks a known PCM sample inside the three-beat clip and again
inside the one-beat prefix.

Open a project with two Clips cells pointing to the same missing absolute WAV
and a different WAV under the project directory at the joined path. The relink
list shows the authored path once. Relink it, save and reopen to verify both
cells use the replacement. Repeat with a file URL and with the intended WAV present.

In either window, open the Score context menu with two items selected or open
the first or last scene's actions. Arrow to the unavailable Copy or Move command
and read its reason. Open Copy to Clips for a single Score item, remove it from
another view, then press Escape. Focus returns to the Track group and Tab reaches
the next Score item. Dismissing the picker adds no history entry.

Local validation passed all 29 Clips Chromium tests, the workspace suite
(3,518 data, 7,060 app, 52 CLI and 18 native engine tests), lint, the host-test
typecheck, app builds and API documentation generation.

## Phase 12 regressions

The main process records which owners reported each missing path when opening
the project. Confirming a repair updates matching references in those owners
through one history action at the current revision. Dismissal and project
replacement end the repair session. If Save As moves the file before repair,
the main process still matches the clip's original authored path and rebases
the chosen replacement to the clip's in-memory media directory.

Open a project where a legacy Score AudioFile and a Clips AudioClip share an
absolute path string. Supply a different WAV in the project directory at the
joined path and leave the intended absolute WAV missing. Repair the single
reported path, undo, redo, save and reopen. Verify Score still resolves its
original recording and receives no runtime publications. Remove the project
directory copy to verify a genuinely shared missing path repairs both owners.

The placement dialog owns the captured beat and draft duration. Editing the
duration invalidates the displayed preview and any outstanding request. In a
four-beat loop preview, change the duration to eight beats and verify the
refresh prompt is visible and announced. Activate Refresh Preview with the
keyboard. The new intervals start at the captured beat, the prompt clears, and
Place in Score becomes available. Editing, refreshing, and dismissing the
dialog leave history untouched.

Local validation on macOS 27.0.1 arm64 passed at revision `450662c30` with
Phase 12 applied. The 52 focused host tests and all 30 Clips Chromium tests
passed, including keyboard refresh and placement dialog dismissal in the
detached host. Workspace tests passed with 3,518 data tests, 7,063 app tests,
52 CLI tests, 100 engine-client tests and 18 native CTest cases. The app
host-test typecheck, main/preload/renderer builds, lint and `git diff --check`
also passed.

## Phase 13 regressions

With a populated Live Space cell selected, open the context menu for a null
cell and for a saved LiveObject without a SoundObject. Arrow to Copy to Clips
and read its reason. Enter leaves the picker closed, and the selection and
Set membership are preserved. A direct copy of the saved empty cell reports
that it has no SoundObject. A deleted source reports that the source changed.

In the main and detached Score windows, open Copy to Clips from a Track item
and remove its entire group from another view. When the picker closes, focus
goes to a surviving Score item or the Score layer controls. Removing the
source column in Live Space leaves a stale picker. Escape closes it and
returns focus to a surviving Live cell. A connected opener takes precedence,
and a control that already took focus keeps it. The shared dialog restores
focus in its host document after the current render has finished removing
the source. Dismissal and source removal do not cause a copy.

In a Score copy or clip duplicate, the Track field explains the fixed
destination and its routing. A Live Space copy still offers a Track choice.
Open Edit scene or Edit clip and inspect the explanation beside disabled
Apply. Change the name and restore it to see the explanation return. A blank
rename shows its own field error. These disabled states create no history
entries.

Local validation on macOS 27.0.1 arm64 passed at revision `450662c30` with
Phase 13 applied. The 87 focused application tests, all 36 Clips Chromium
tests, the workspace suite, and lint passed. The host-test typecheck,
main/preload/renderer builds, and `git diff --check` also passed. The empty
Live menu, fixed-Track picker, and unchanged metadata prompt were inspected
at the normal browser viewport size.

## 1. Open an older project and organize scenes

1. Open a disposable copy of [The Living Ocean](../../examples/pieces/stevenYi/06_theLivingOcean/the_living_ocean.blue). Note the individual members of Blue Live Set 1, its enabled cells and the saved indicator. Open Clips from Window → Editors. The project stays clean.
2. With zero Tracks choose **Add Track Layer**. Expect one usable Track and one undo step. In a mixed project add a second Track group, another Track with the same name, and a non-Track layer. The grid shows exactly the root Tracks in Score order.
3. Create “Verse” and “Chorus,” give them distinct colors, mark one Stop, duplicate and reorder. Save, reopen and undo/redo further edits. Move/rename a Track, then remove a populated group in one operation. Check surviving associations, expected dirty status and restored identities on undo.
4. Open an old custom layout, open Clips explicitly and detach it. Use arrow keys, open actions, cancel with Escape, and verify focus returns to the current cell. Switch projects with a dialog open and verify no pending action edits the replacement project.

## 2. Build a mixed-length row

With the engine stopped, click the empty bin body and verify that focus changes without adding a marker. Click the leading square to mark a Stop and again to clear it. With the bin body focused, use Shift+F10 to find the same Stop action in the context menu. Double-click the blank bin body or press Enter while it has focus, then enter a note in the PianoRoll. Undo the note, then the creation. The bin should be clear. Repeat creation from a marked bin and verify Undo restores the filled square. Right-click another empty bin, dismiss the chooser and check that history is unchanged. Reopen it, choose a compatible SoundObject, then double-click its name to reopen its own editor. Repeat with the Clips panel detached.

On separate Tracks prepare a one-bar PianoRoll, a four-bar phrase and a short zero-fade file-backed cymbal. Copy one source at a time through **Copy to Clips**. Set drums to Loop and leave bass and cymbal as One-shot. The ordinary clipboard, source start positions, routing and original content survive. Replace one cell directly, then Undo and Redo. Duplicate it to another scene and edit its name/color/mode. Undo restores the original destination and identities.

Use an individual Live Space cell from a multi-member Set. Choose its destination Track and scene. Verify the Set, enabled state and trigger/repeat controls before and after. Attempt an incompatible PolyObject, an unresolved Instance and a stale destination. Each produces a useful reason with zero project writes. A valid project-library Instance remains linked through copy, library replacement/undo and project reopen. Removing the only Score use of a file leaves the clip-owned path resolvable. Missing dormant media or Scala tuning data does not interrupt an unrelated Score render.

In docked and detached panels, Tab to a Score item or populated Live Space cell and press Shift+F10. Choose **Copy to Clips** with the arrow keys and Enter. Confirm with a destination, then repeat and cancel with Escape. Focus returns to the source in both cases. If A was selected and B was copied, **Trigger Selected** still targets A.

## 3. Place at the playhead

1. In 4/4 set the Score cursor to bar five (beat 16 from zero). Preview the mixed-length row for 16 beats. Expect drum starts at 16, 20, 24 and 28, one bass at 16 and one cymbal at 16. Stop/Keep Playing columns have no placements. Confirm once, undo once, redo once.
2. Put an existing item at the exact end of a proposed interval. It survives. Move it inside the interval on the last participating Track. Preview identifies the conflict and no Track receives new material. Existing material in a short One-shot's trailing gap also survives.
3. Use a three-beat audio Loop and a four-beat phrase. Expect one full audio clip plus a one-beat prefix that retains the file offset. Repeat with a three-beat SoundObject whose duration setter stretches content. Four beats reports the cut, six beats allows two intact copies. Verify the original scene is identical afterwards.
4. Repeat across a tempo change with second- and frame-based source durations. Check endpoints against the same items on Score. Preview while playing, allow the pointer to advance and confirm at the displayed anchor. Open two previews in separate hosts, change the Score, then confirm the stale one. No duplicate or partial placements result.
5. During ordinary Score playback and while playback is preparing, edit, undo and redo a Clips-only change. The runtime revision, voices and Blue Live session show no relaunch or extra scheduling. An actual Score placement follows existing Spec 124 reconciliation on commit/undo/redo.

## 4. File compatibility

Compare the scene-free fixture's canonical round trip at default settings with the pre-feature writer. Change just the launch grid, save and reopen. Repeat with just a legato mode. Each empty project should keep its chosen setting. Save a file with scenes, reopen it, and compare order, IDs, independent content and library references. Move the Clips section ahead of Score in the test input. Duplicate a cell, add an unsupported attribute, and point one clip at a missing Track in three separate copies. Each invalid load produces a contextual diagnostic while the active project remains usable and unmodified. Keep older-reader compatibility instructions visible where users first author Clips data. [XML contract](contracts/project-xml.md)

## 5. Launch on the realtime output

1. Select a Clips-capable Blue Engine, stereo output at 44.1 or 48 kHz, and a control block of 64. Stop the Score. Use a fixed tempo. Put a short, repeating drum clip on one Track and a longer bass loop on the next in a scene named Verse. Use the Tracks’ normal instruments with notes or verified mono/stereo files for the two sources.
2. Click Verse's triangle. Both Tracks start together. In a second scene named Fill, put a different clip on the drum Track and leave the bass bin blank. Launch Fill mid-cycle and listen for the bass continuing on its original pulse.
3. In a Break scene, set a Stop on the bass Track and leave the drum Track blank. Launch Break. Only the bass releases. Click the active drum bin's leading control to stop it. Exercise a short One-shot and watch its control return to Play at the end.
4. Start Verse again. Try a scene containing an unreadable file alongside a valid replacement. Both running clips should continue and the grid should give the reason. With Clips open in a second window, delete one sounding clip and undo. Both grids should reflect its release and the restored clip should be ready for a new launch.
5. Stop transport and reopen the saved project. Runtime indicators clear. Launch and Stop alone leave the file and undo history unchanged.
6. Create a four-beat, one-shot PianoRoll with a 1.25-beat note. Assign the oscillator and envelope from the [Clips manual](../../docs/manual/clips.qmd) to its Track. Launch the clip and check for stereo signal during the note, silence in the remaining beats and the return of the Play button at beat four. Launch the scene and stop the clip with its lit square.

## 6. Edit a playing loop and exchange SoundObjects

1. Launch a four-beat PianoRoll in Loop mode. Drag a note to another pitch after its onset. Listen for the new pitch on the next pass. Remove all notes, then undo while the blank loop continues. A second Track should retain its original beat.
2. Cut a single PianoRoll from Score, then paste into a blank bin on another Track. Cut the clip and paste at a different beat on the timeline. Check the notes and duration. Undo the paste and the cut separately.
3. Copy a looping clip and paste over a Stop marker. Verify the new copy’s mode, Undo to restore the marker, and Redo to restore the copy with the same ID. Repeat the shortcuts with Clips detached.

On macOS, an editor drag in a temporary copy of `clips_test.blue` committed a different scale degree while the four-beat BlueSynthBuilder clip stayed active. With the same compiled instrument at 44.1 kHz and 120 BPM, a pitch probe read the original pitches before frame 88,200 and the edited pitch at frame 88,256, the first 64-sample block at or after the wrap.

## 7. Switch on a bar line and read mixer levels

1. Start a looping clip with Launch Quantization at **1 Bar** and Launch Mode at **Trigger from Start**, their defaults. Open Mixer and watch the routed Track and Master. During the bar, launch another clip on the same Track. The first clip keeps sounding and the second shows a clock. At the next downbeat the second becomes active at its beginning.
2. Queue another launch and click its clock to cancel it. The playing clip keeps its place. Queue it again, then choose a third clip on that Track. Only the last choice starts. Use a scene with a Stop marker and check that the Track stops when the other Track changes clips.
3. Set the grid to **1/4** and switch during a beat, then select **None** and switch again. Save, reopen and verify the selected grid. Undoing a grid change restores the previous setting. Transport Stop clears both playing and queued indicators and the mixer readings.

In an isolated copy of `clips_test.blue` on macOS, the built Electron app showed a held peak of −2.8 dBFS on both `rdx` and Master while its PianoRoll loop played. Switching bins showed a pending launch followed by the new active clip. Transport Stop cleared both readings. At 48 kHz and 123 BPM in 4/4, the stock Csound regression renders only the old instrument level before the downbeat and the new level at frame 93,696, the first 64-sample block after the bar line. The native timing regression also checks a 3/4 to 5/8 meter change and a cancellation delivered on either side of the downbeat.

## 8. Hear the three entry positions at the same downbeat

1. Use 4/4, a **1 Bar** grid and **Trigger from Start**. Put a looping guide on one Track. On another Track, put a four-bar loop in one scene and a different four-bar phrase in the next. Give each bar of the phrase a distinct note or recorded sound.
2. Start the guide at project bar 1. Switch in the first loop at project bar 2. During bar 2 choose a Launch Mode and queue the phrase for bar 3. Repeat this setup for each mode.
3. Listen at the downbeat of project bar 3. **Trigger from Start** plays phrase bar 1. **Legato from Clip** plays phrase bar 2 because the outgoing loop has played one bar. **Legato from Project** plays phrase bar 3. In all three cases the guide stays in time. Launching the entire scene uses the same rule on each Track.
4. Repeat with **None** and switch between bar lines. Try a shorter incoming clip, a One-shot, and a Track where the outgoing clip ends before the switch. The incoming position wraps to its length. A One-shot ends after the remaining portion. Legato from Clip starts at zero when there is no playing source.
5. Change Launch Mode while a switch is queued. The queued switch uses the original choice. Save and reopen a project with non-default values for both controls. Change and undo each setting individually, including with the Clips panel detached.

This scenario was verified in the built Electron app with a 120 BPM project, a mono WAV containing a different level in each bar, and a 0.25-second source offset. On the downbeat of project bar 3, the Media strip read −27.4, −16.2 and −6.8 dBFS for Trigger from Start, Legato from Clip and Legato from Project respectively. Those levels match the first, second and third bars of the file after mixer panning. Stock Csound tests also verify note entry on the engine block and compare all five file fade shapes against uninterrupted playback.
