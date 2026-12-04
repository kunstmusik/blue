# Quickstart — Verify Clips and scene authoring

Use this guide after implementation. Work on disposable copies of projects. A cold checkout requires the toolchain and workspace prerequisites in the repository README. The authoring flows below run with the audio engine stopped.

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

## 1. Open an older project and organize scenes

1. Open a disposable copy of [The Living Ocean](../../examples/pieces/stevenYi/06_theLivingOcean/the_living_ocean.blue). Note the individual members of Blue Live Set 1, its enabled cells and the saved indicator. Open Clips from Window → Editors. The project stays clean.
2. With zero Tracks choose **Add Track Layer**. Expect one usable Track and one undo step. In a mixed project add a second Track group, another Track with the same name, and a non-Track layer. The grid shows exactly the root Tracks in Score order.
3. Create “Verse” and “Chorus,” give them distinct colors, mark one Stop, duplicate and reorder. Save, reopen and undo/redo further edits. Move/rename a Track, then remove a populated group in one operation. Check surviving associations, expected dirty status and restored identities on undo.
4. Open an old custom layout, open Clips explicitly and detach it. Use arrow keys, open actions, cancel with Escape, and verify focus returns to the current cell. Switch projects with a dialog open and verify no pending action edits the replacement project.

## 2. Build a mixed-length row

On separate Tracks prepare a one-bar PianoRoll, a four-bar phrase and a short zero-fade file-backed cymbal. Copy one source at a time through **Copy to Clips**. Set drums to Loop and leave bass and cymbal as One-shot. The ordinary clipboard, source start positions, routing and original content survive. Replace one cell and cancel once before accepting. Duplicate it to another scene and edit its name/color/mode. Undo restores the original destination and identities.

Use an individual Live Space cell from a multi-member Set. Choose its destination Track and scene. Verify the Set, enabled state and trigger/repeat controls before and after. Attempt an incompatible PolyObject, an unresolved Instance and a stale destination. Each produces a useful reason with zero project writes. A valid project-library Instance remains linked through copy, library replacement/undo and project reopen. Removing the only Score use of a file leaves the clip-owned path resolvable. Missing dormant media or Scala tuning data does not interrupt an unrelated Score render.

In docked and detached panels, Tab to a Score item or populated Live Space cell and press Shift+F10. Choose **Copy to Clips** with the arrow keys and Enter. Confirm with a destination, then repeat and cancel with Escape. Focus returns to the source in both cases. If A was selected and B was copied, **Trigger Selected** still targets A.

## 3. Place at the playhead

1. In 4/4 set the Score cursor to bar five (beat 16 from zero). Preview the mixed-length row for 16 beats. Expect drum starts at 16, 20, 24 and 28, one bass at 16 and one cymbal at 16. Stop/Keep Playing columns have no placements. Confirm once, undo once, redo once.
2. Put an existing item at the exact end of a proposed interval. It survives. Move it inside the interval on the last participating Track. Preview identifies the conflict and no Track receives new material. Existing material in a short One-shot's trailing gap also survives.
3. Use a three-beat audio Loop and a four-beat phrase. Expect one full audio clip plus a one-beat prefix that retains the file offset. Repeat with a three-beat SoundObject whose duration setter stretches content. Four beats reports the cut, six beats allows two intact copies. Verify the original scene is identical afterwards.
4. Repeat across a tempo change with second- and frame-based source durations. Check endpoints against the same items on Score. Preview while playing, allow the pointer to advance and confirm at the displayed anchor. Open two previews in separate hosts, change the Score, then confirm the stale one. No duplicate or partial placements result.
5. During ordinary Score playback and while playback is preparing, edit, undo and redo a Clips-only change. The runtime revision, voices and Blue Live session show no relaunch or extra scheduling. An actual Score placement follows existing Spec 124 reconciliation on commit/undo/redo.

## 4. File compatibility

Compare the scene-free fixture's canonical round trip with the pre-feature writer. Save a file with scenes, reopen it, and compare order, IDs, independent content and library references. Move the Clips section ahead of Score in the test input. Duplicate a cell, add an unsupported attribute, and point one clip at a missing Track in three separate copies. Each invalid load produces a contextual diagnostic while the active project remains usable and unmodified. Keep older-reader compatibility instructions visible where users first author Clips data. [XML contract](contracts/project-xml.md)
