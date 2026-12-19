# Desktop fonts and app icon

## Source and ownership

Java Blue at [3ca3f4057](https://github.com/kunstmusik/blue/tree/3ca3f40579c48a023299a68130d8ab6b9e950974) registers 12 faces in [Fonts.java](https://github.com/kunstmusik/blue/blob/3ca3f40579c48a023299a68130d8ab6b9e950974/blue-plaf/src/main/java/blue/plaf/fonts/Fonts.java). The desktop includes the same [font files and attribution](../../../apps/blue-gpui/assets/fonts/NOTICE.txt). Their original license matches [Apache-2.0](../../../LICENSES/Apache-2.0.txt) after newline normalization. The [application icon](../../../packages/blue-app/assets/blue.icns) is the Blue artwork revised in `abe0168c7`.

The [startup code](../../../apps/blue-gpui/src/fonts.rs) registers Roboto in the process. The [macOS bundle](../../../apps/blue-gpui/macos.sh) declares `blue.icns` in `CFBundleIconFile`. Verify `Contents/Resources/blue.icns` against the source and inspect the font notice and license under `Contents/Resources/licenses/`. The native icon applies to the bundle. Windows and Linux installers are outside this change.

## BSB compatibility

Java BSBLabel, BSBGroup and BSBKnob default to plain Roboto at size 12. The [Rust widget model](../../../rust/crates/blue-data/src/project/bsb/widget.rs) owns family, size and style. Style bits 1 and 2 denote bold and italic. Preserve them and all authored families independently of host availability. The [app typography floor](../../../DESIGN.md#typography) does not apply to BSB project text.

[BSBLabel.java](https://github.com/kunstmusik/blue/blob/3ca3f40579c48a023299a68130d8ab6b9e950974/blue-core/src/main/java/blue/orchestra/blueSynthBuilder/BSBLabel.java) and the [TypeScript reader](../../../packages/blue-data/src/instruments/blue-synth-builder/bsb-label.ts) derive pre-v2 label fonts from legacy text. Version 2 reads the explicit font. The [differential fixture](../../../rust/parity/project4.mjs) includes an unversioned plain label and a v2 label with a synthetic family, size 8 and style 3. Run `pnpm rust:parity --target all --fixture "BSB literal controls"` and `pnpm rust:verify` for project and standalone coverage.

An exploratory unversioned label with an explicit font surfaced a separate gap. Java and TypeScript treat it as legacy text, while Rust currently retains that explicit font. Before expanding legacy BSB support, establish an acceptance rule for conflicting sources and cover Swing HTML, entities, missing fields and save behavior at each entry point.

## Verification and future editor work

`pnpm rust:ui:test` checks that changing the proportional family preserves the UI and monospace baselines. The macOS test resolves four distinct Roboto faces and an unavailable family through GPUI's Apple text backend. It verifies authored size 6, scaled advances, raster bounds, nonempty glyphs and character hit targets at all 26 [app zoom levels](../../changes/add-app-zoom/evidence.md). Bundle checks verified the icon, license, notice and executable by byte comparison.

Before accepting a BSB editor, compare measured text with painted bounds, selection and hit targets for labels, knob captions, groups and dropdowns. Cover missing families, small sizes, bold italic, multiline text, local magnification and app zoom. Use [the Electron geometry tests](../../../packages/blue-app/src/renderer/browser/bsb-geometry.browser.test.tsx) and Java behavior as references. Font loading alone does not establish widget layout parity.

## Trusted Java playback

The [desktop command](../../../apps/blue-gpui/README.md#play-a-trusted-java-project) scopes Java to the current document. The project history owns committed editable content. Read-only playback retains the loaded document without a history. Only Play clones a snapshot for the [opt-in host](../host-execution/evidence.md#java-execution). The player tracks one generation or engine run. Stop or a committed change cancels the active request. Identity checks discard late success or failure after replay. A worker lock serializes cancellation cleanup and replay. Shutdown signals cancellation and waits within GPUI's quit budget. The JVM watches the parent independently. The foreground updates the CSD and starts audio only on a current success.

[Headless tests](../../../apps/blue-gpui/src/workbench/docking_test.rs) exercised opt-in parsing, inert load, committed content with a pending draft, stop, apply, undo, redo missing-JAR diagnostics and a read-only retry with an injected player. [Player tests](../../../apps/blue-gpui/src/engine.rs) reject a late success while a newer request is active. Offline engine checks cover the trusted fixtures separately. No audible device or physical display check was performed for this change.

## Phase 11 project files

[Java BlueProjectManager at 3ca3f405](https://github.com/kunstmusik/blue/blob/3ca3f40579c48a023299a68130d8ab6b9e950974/blue-projects/src/main/java/blue/projects/BlueProjectManager.java) scopes the file and directory to the active project and routes the first save through Save As. Compare the [Electron menu](../../../packages/blue-app/src/main/application-menu.ts) at `d88265794`. GPUI uses separate windows and requires unused destinations for Save As. The original [Untitled template](../../../apps/blue-gpui/samples/Untitled.blue) gives the current editors a playable score and an instrument. It deliberately differs from starting with empty layers.

[GPUI integration tests](../../../apps/blue-gpui/src/workbench/files_test.rs) drive File, shortcut and native picker responses, exercise project isolation and quit, and read back disposable saves. [History tests](../../../apps/blue-gpui/src/history.rs) cover branching and undo. [Session tests](../../../apps/blue-gpui/src/project/session.rs) cover conflicts and saved checkpoints. Run `pnpm rust:ui:test`. TypeScript and Node WASM matched on realtime and disk CSD for the original and two edits. Both starter renders passed Csound 7.1 syntax checks. With output disabled, Csound processed five notes in four seconds at a stereo peak of 0.07998. The macOS zoom probe verified the untitled workbench's first paint in two windows across a seed launch and two restarts. This does not verify physical picker interaction, the system's Dock Quit command, audible output or zoom timing.

The [desktop instructions](../../../apps/blue-gpui/README.md#work-with-projects) describe the supported workflow. Check native dialogs on each platform by cancelling a first save, saving to a new name, reopening for editing and using Save As after another change. Confirm the original and new files independently. Use Dock → Quit with a pending edit in another window and cancel to check the native veto. The guard is bound to the GPUI 0.3.0 delegate. Raw Csound buffers remain in memory only. Revisit external command permissions after the desktop is working at Electron feature parity.

## Phase 15 project transport

[Java TransportControls](https://github.com/kunstmusik/blue/blob/3ca3f40579c48a023299a68130d8ab6b9e950974/blue-ui-core/src/main/java/blue/ui/core/toolbar/TransportControls.java) defines rewind. Compare [Electron PlaybackControls](../../../packages/blue-app/src/renderer/components/menu-bar/PlaybackControls.tsx), [formatters](../../../packages/blue-app/src/renderer/components/menu-bar/toolbar-formatters.ts) and [project navigation](../../../packages/blue-app/src/renderer/stores/project-store.ts) at `b66af5504`. The [project editing evidence](../project-editing/evidence.md#phase-15-render-range) covers the ruler and history. This increment uses original Blue code, existing GPUI icons, the same Rust GPL-3.0-or-later scopes and the existing MIT [native engine](../../../native/blue-engine/LICENSE.txt) with its [third-party notices](../../../native/blue-engine/THIRD_PARTY_NOTICES.md). No dependency or packaged asset was added.

The [player](../../../apps/blue-gpui/src/engine.rs) owns one generation or run, including a temporary CSD, command, monitor and cancellable stdout and stderr readers. [Blue Engine](../../../native/blue-engine/README.md) optionally reports completed Csound blocks in microseconds, excluding startup. The monitor samples one position for the toolbar and playhead. The player reuses the committed snapshot only after successful exit with positive progress and drained pipes. A Csound instrument error also fails the progress-enabled run. Stop cancels generation or the monitor, releases the child and joins the readers even if a descendant retains a pipe. Playback does not automatically resume after a range edit.

Verified on macOS ARM64 with Csound 7.1. A silent 123 ms render reported 0, 40, 80, 120 and 123 ms. The same run without opt-in produced no telemetry. A stalled consumer did not prevent completion. A missing sample caused a nonzero exit with telemetry enabled. The GPUI offline integration test rendered beats 1 through 1.5 of the starter, observed a second pass from the same file and checked deletion on Stop. The packaged app displayed a two-beat selection after dragging from beat 1 to 3. Undo reversed Loop and then the range and restored the savepoint. Automated [toolbar tests](../../../apps/blue-gpui/src/workbench/transport_test.rs) cover narrow layouts, history, keyboard Follow, draft guards and stopping generation. The zoom probe verified first paint in both windows at launch and two restarts.

The player remains a one-shot Csound host. A loop can have a gap, the clock can lead the device by buffered audio and a command-line override pointing at an older engine can lack progress. Follow is window-local. Pause, live seek, alternate clock formats, editing marker definitions, physical audio checks and testing on Windows and Linux remain open.

## Electron transport comparison

On 2026-12-18 the reference was the Electron desktop at `bd6766138`. The [toolbar](../../../packages/blue-app/src/renderer/components/menu-bar/MainToolbar.tsx), [controls](../../../packages/blue-app/src/renderer/components/menu-bar/PlaybackControls.tsx), [readouts](../../../packages/blue-app/src/renderer/components/menu-bar/ToolbarDisplays.tsx), [formatters](../../../packages/blue-app/src/renderer/components/menu-bar/toolbar-formatters.ts), [live controls](../../../packages/blue-app/src/renderer/components/menu-bar/ToolbarBlueLive.tsx) and [stylesheet](../../../packages/blue-app/src/renderer/styles/index.css) define the target. The [ruler](../../../packages/blue-app/src/renderer/components/workbench/panels/score/ColumnHeader.tsx) and [score overlays](../../../packages/blue-app/src/renderer/components/workbench/panels/score/ScoreOverlayLines.tsx) define range and cursor colors. This is original Blue code in the existing GPL-3.0-or-later scopes, using the [existing icons and fonts](../../../apps/blue-gpui/README.md#provenance). The macOS host directly uses the two AppKit and Foundation bindings already linked by GPUI. The [bundled MIT notice](../../../apps/blue-gpui/assets/objc2-MIT.txt) records their versions and upstream revision.

Compared screenshots of both running macOS ARM64 apps with the dark theme, 1200 logical pixels of width, Retina 2× and 100% app zoom. Open the same disposable copy of [Untitled.blue](../../../apps/blue-gpui/samples/Untitled.blue) for editing with Follow enabled. Inspect the idle state, drag between beats 1 and 3, then click Loop and undo the two edits. The two time cards in the [GPUI transport](../../../apps/blue-gpui/src/workbench/transport.rs) occupy the same horizontal positions as Electron. Coordinates below are logical pixels from the window's left edge.

| Check                  | Electron                                                  | GPUI                                                  |
| ---------------------- | --------------------------------------------------------- | ----------------------------------------------------- |
| Left buttons           | x = 12, 54, 96, 138, 180, 222, 264, 306, each 36 wide     | Same positions and widths                             |
| Playhead and Selection | 402–594 and 606–798, midpoint 600                         | Same bounds, independent of the controls              |
| Idle                   | `0.00`, `0:00.000`, three dashes, Stop dimmed             | Same values and state                                 |
| Range and Loop         | `1.00`, `0:01.000`, `1.00  3.00  2.00`, blue F and Repeat | Same values and toggles, including accessibility text |
| Cleared                | Follow stays on, Loop off, zero and dashes                | Same state after undo                                 |

The first comparison showed heavier headings and a blue range fill in GPUI. The second used a lighter bundled Roboto face on macOS, the 20-pixel ruler, green fill, green start and yellow end. GPUI's monospace rasterization still looks slightly heavier. The orange playback cursor was checked against source, without an audible run. The score pane still uses a beat-only ruler and a local horizontal scale. Electron’s alternate ruler tick labels, snap controls, marker lane and remaining dock layout are separate work.

Project Audio appears disabled in GPUI because the one-shot player cannot start a shared session. Electron could enable it with the installed shared engine. All Notes Off was disabled in both captures. GPUI lacks Blue Live and independent format overrides. The readouts follow project formats. Below 1190 effective pixels they move above playback. At 300% in a 480×510 window, the transport prioritizes Play, Stop, Follow, Loop and the Playhead values. Timing details remain available by hover and accessibility label. The **Playback** menu retains navigation commands. The source editor gives up its status strip below 174 effective pixels of usable height. The active macOS window updates Follow and Loop in the existing native menu. GPUI 0.3.0 retains command handlers when menus are reinstalled, so only the checkmarks change. Other platforms have a separate menu row. [Fallback tests](../../../apps/blue-gpui/src/menus/tests.rs) exercise compact and expanded menus, keyboard-first activation and focus. Windows and Linux desktop appearance remains unverified.

The [timeline](../../../apps/blue-gpui/src/workbench/timeline/ruler.rs) owns a temporary range during a drag. The readouts consume that range until release or cancellation. The document still receives one history entry on commit. Cueing beat zero while it is already selected only reveals the start. A playback failure reveals Output. A later edit leaves it closed if the user hid it.

Compared the [display formatter](../../../apps/blue-gpui/src/workbench/transport/format.rs) with live Electron functions for tempo ramps, negative positions before the first tempo point, tick and frame rounding, drop-frame timecode and the disabled secondary ruler. The project tempo controls the idle clock and range values. During playback the engine determines beats and the displayed clock advances by elapsed seconds from the committed project start. A Csound Global Score tempo can therefore change the live beat without rewriting the project's time labels.

[Geometry and command tests](../../../apps/blue-gpui/src/workbench/transport_test.rs) exercise both sides of the responsive breakpoints. [Zoom tests](../../../apps/blue-gpui/src/workbench/zoom_test.rs) cover 50–300% and menu dispatch with an editor focused. Run `pnpm rust:ui:test`, the [desktop checks](../../../apps/blue-gpui/README.md#checks), `pnpm rust:verify`, `pnpm test`, `pnpm lint` and `pnpm spec:check`. The Rust, Node WASM and Chromium WASM compatibility sweep still accepted all 134 example paths (77 unique projects), both original and canonical.

The GPUI suite passed 110 tests. The silent Csound loop and stop test passed separately. The two tests that play through a physical device were skipped. A seed launch and two restarts verified first paint in both windows. On macOS, the Playback menu and keyboard shortcut changed Follow in the comparison window. A new window opened with Follow on and Loop off. Closing it restored the first window’s Follow off, Loop on and 1–3 beat range. Loop Rendering changed that window’s Loop setting. Project undo restored the initial range and Loop state. A separate one-off AppKit test read both installed `NSMenuItem` states after each of the four Follow and Loop combinations. Both items kept their identities and showed the expected checkmarks.

## Project time rulers

The [Electron time bars](../../../packages/blue-app/src/renderer/components/workbench/panels/score/ColumnHeader.tsx), [score extent](../../../packages/blue-app/src/renderer/components/workbench/panels/ScorePanel.tsx), [horizontal scale](../../../packages/blue-app/src/renderer/components/workbench/panels/score/useScoreWheelZoom.ts) and [theme](../../../packages/blue-app/src/renderer/styles/index.css) at `414821b75` define the reference. The [GPUI marks](../../../apps/blue-gpui/src/workbench/timeline/marks.rs) follow these Blue GPL-3.0-or-later sources in the same license scope. The desktop borrows meter starts, project tempo, rate and ruler state from [Rust Transport](../../../rust/crates/blue-data/src/project/transport.rs). XML, the WASM interface, playback tempo and notices are unchanged.

Open a disposable copy of [Untitled.blue](../../../apps/blue-gpui/samples/Untitled.blue). Put a version 2 `timeState` in the root score with zoom iterations 0, BBT above TIME, the secondary ruler enabled, and tempo, meter and marker rows hidden. The direct desktop comparison used macOS ARM64, 1200 logical pixels of width, Retina 2×, dark theme and 100% app zoom. Drag from beat 1 to beat 3 on the primary ruler, click the secondary ruler, then undo.

| Observation                   | Electron                                    | GPUI                                      |
| ----------------------------- | ------------------------------------------- | ----------------------------------------- |
| Beat 0 and beat 4             | x = 212 and 612                             | Same                                      |
| Row heights                   | 20 logical pixels each                      | Same                                      |
| Musical marks                 | `1`, `1\|2`, `1\|3`, `1\|4`, `2`            | Same major and half-height minor ticks    |
| Clock marks                   | `0:00` through `0:04` at the same positions | Same                                      |
| Range                         | `1.2.0`, `1.4.0`, length `1.3.0`            | Same selection and playhead at `0:01.000` |
| Click on clock row, then undo | No change, then three dashes                | Same                                      |

A one-off comparison ran Electron’s `__testOnly.computeMarks` and Rust against 15 cases. All 1,217 in-range ticks matched on labels, major flags and beat position within `1e-12`. Cases included disabled tempo, a 60–120 BPM ramp, a 48 kHz sample ruler, mixed 3/8 and 5/4, 300 bars of 2/4 followed by 7/8, 23.976 fps, the 29.97 drop-frame minute boundary and a tick exactly at the end of a 124 BPM score. The [unit tests](../../../apps/blue-gpui/src/workbench/timeline/marks/tests.rs) retain focused examples. The desktop caps generated marks at 2,048 per row, preserving major marks when thinning dense scores. Negative and very long scores keep a bounded fitted scale.

The [timeline](../../../apps/blue-gpui/src/workbench/timeline.rs) owns the beat axis for picking, painting, snapping and follow. The [range gesture](../../../apps/blue-gpui/src/workbench/timeline/ruler.rs) lives on the primary row only. It previews without writes, commits once on release and cancels on Escape, lost focus, loss of capture or changed geometry or revision. The secondary row has no overlays. Local PolyObject views still use local beats. The existing dock layout, score controls, group headings and rows differ from Electron, so the panel’s usable width and vertical position differ. Configuration dialogs and dedicated marker, meter and tempo lanes remain separate work.

The [Electron snap grid](../../../packages/blue-app/src/renderer/components/workbench/panels/score/snap-grid-utils.ts) supplied 19 BAR and AUTO expectations across 3/4, 5/8 and 7/16. The new model tests cover earlier ties, resetting subdivisions at each measure, and coarse automatic snapping. A GPUI click near 2.8 beats in 3/4 now lands on the measure line at beat 3.

Review caught omitted minor ticks in mixed meter, a last SMPTE mark lost to floating-point inversion, interval changes from rounding the project horizon, and clipping of late ranges and the terminal playhead. The regression cases include a 5,241-beat score and a change of app zoom mid-drag. At 6,400 logical pixels per beat the renderer budgets only the drawable span, producing 513 TIME ticks at 0.02 s intervals. The FRAME snap mode now converts via elapsed seconds and the physical SMPTE rate. At 24 fps the 1-second mark on a linear 60–120 BPM ramp over four beats stays at beat 1.07179677 when clicked. Fractional frame rates use the exact ratio, including 30000/1001 for 29.97.

The desktop checks exercise zoom restarts and the offline engine loop on macOS. These checks leave audio devices closed. Windows and Linux rendering have not been compared.

## Welcome screen

The [Electron shell](../../../packages/blue-app/src/renderer/App.tsx), [welcome view](../../../packages/blue-app/src/renderer/components/welcome/WelcomeScreen.tsx), [settings store](../../../packages/blue-app/src/renderer/stores/settings-store.ts), [open and save events](../../../packages/blue-app/src/renderer/hooks/use-ipc-listeners.ts) and [theme](../../../packages/blue-app/src/renderer/styles/index.css) at `414821b75` define this behavior. The [GPUI view](../../../apps/blue-gpui/src/welcome/view.rs) and [inactive transport](../../../apps/blue-gpui/src/workbench/transport.rs) use the same Blue GPL-3.0-or-later scope and the existing GPUI Kit Lucide FilePlus and FolderOpen icons. Existing ISC and Feather MIT notices apply. There are no new dependencies.

The [welcome window](../../../apps/blue-gpui/src/welcome.rs) owns one pending picker. The window has no project, document history or player. Cancellation returns to the choices. A load failure leaves the window available and reports the problem. A successful choice replaces the welcome view in that window. Closing or replacing the view invalidates pending responses. Existing documents retain independent windows and their unsaved-work checks. The playable [starter](../../../apps/blue-gpui/samples/Untitled.blue) remains the GPUI new project.

The app owns the ten [recent paths](../../../apps/blue-gpui/src/recents.rs). Each successful editable open or save promotes its native path, including an editable project that cannot yet generate CSD. No project contents or Java settings go into preferences. Read-only launches stay out of the list because reopening from this screen opens for editing. Labels escape names containing control characters or non-Unicode data. A separate lock file serializes reading, updating and replacing preferences across processes. Invalid settings yield an empty list. A failed settings write leaves the project save intact. A failed removal keeps the row visible for retry.

To reproduce the desktop comparison, launch each app with a fresh profile on macOS ARM64 at 1200 logical pixels wide, Retina 2×, dark theme and 100% app zoom. Check the empty screen, open the disposable dual-ruler project described above, then quit and relaunch with the same profile.

| Observation            | Electron                                                                                       | GPUI                  |
| ---------------------- | ---------------------------------------------------------------------------------------------- | --------------------- |
| Inactive bar           | Seven disabled controls, Follow on, no power button, centered readouts, disabled All Notes Off | Same layout and icons |
| Playhead and selection | `0.00`, `0:00.000`, three dashes                                                               | Same                  |
| Empty state            | Blue title and Csound subtitle centered at x = 600, no recent list                             | Same                  |
| Button bounds          | x = 404–568.5 and 584.5–796, height 46                                                         | Same                  |
| One recent project     | Buttons shift up by 55.5, heading starts at x = 376, filename and path at x = 388              | Same                  |

The default macOS Electron window includes the title bar in its 800-pixel height. GPUI requests 800 pixels of content, so its centered group is about 16.5 pixels lower on screen. Both center in the space below the transport. GPUI wraps the buttons and scrolls the body for narrow or highly magnified windows. A keyboard focus ring separates from the button fill with a dark gap. Open and Remove are separate accessible controls. The macOS menu stays in the system bar.

In the running GPUI app, cancelling the native picker left both choices usable. New opened one editable Untitled score. After a restart, Cmd+O opened the disposable project. The next launch showed one recent item. Three Tabs and Return reopened that file. Removing its entry after relaunch hid the list, and its SHA-256 stayed unchanged.

Run `pnpm rust:ui:test` for the [welcome scenarios](../../../apps/blue-gpui/src/welcome/tests.rs), [file and save tests](../../../apps/blue-gpui/src/workbench/files_test.rs) and preference checks. They cover picker cancellation and replacement, stale replies, invalid and missing files, Java isolation, clean and failed saves, Save As, distinct native spellings, contention and retry, and keyboard navigation of ten items at 300% in a 480 × 620 window. Physical comparison covered macOS only. These checks do not measure zoom latency or audio hardware.

## Phase 17.75 independent project sessions

Electron at `8c5fb47b6` separates [project sessions](../../../packages/blue-app/src/main/project-session.ts) and [history](../../../packages/blue-app/src/main/project-history.ts). In GPUI the [project editor](../../../apps/blue-gpui/src/project.rs) coordinates the draft, selection and prompt tickets. [Details](../../../apps/blue-gpui/src/project/details.rs) renders that state. The workbench keeps named panel handles, playback and the lifetime of each open project. Rebuilding a dock or revealing a different score leaves unrelated title and instrument buffers intact.

[ProjectSession](../../../apps/blue-gpui/src/project/session.rs) separates editable, read-only and failed loads. A validated edit invalidates old playback before synchronous publication. [ProjectFile](../../../apps/blue-gpui/src/project/file.rs) checks the previous bytes before replacing a file. A competing writer after the last check remains possible. A failed write keeps the accepted edit undoable and the prior saved checkpoint intact. A cancelled or superseded prompt releases only its own ticket. A successful Save As updates the destination and clears the path-specific Java opt-in.

Ran `pnpm rust:ui:test` on macOS ARM64, both Clippy configurations, the debug bundle, the two-restart zoom probe and the silent engine repeat/stop check. Review regressions exercise a title selection across a score switch and cancellation of a clean Save As after a redraw followed by a Loop click. The tests simulate picker responses. This extraction adds no new controls and makes no audible-output claim.

## Workbench lifecycle and recent publication

The [writer](../../../apps/blue-gpui/src/recents/worker.rs) applies queued recent-list operations in order against the locked disk state. The UI updates immediately. A failed removal restores the row while retaining concurrent disk changes and newer local operations. [Storage and lifecycle tests](../../../apps/blue-gpui/src/recents/tests.rs) exercise contention, malformed data, publication failure, retries and a gated writer during quit. Normal quit drains on a worker within GPUI’s grace period. A stalled volume or forced termination can still interrupt the last write. Startup reads and project open and save remain synchronous. Moving save off the UI thread requires preserving conflicts, draft ownership and save-before-close ordering.

The [workbench](../../../apps/blue-gpui/src/workbench.rs) updates dock geometry and native menus on state transitions. Output and details reuse prepared content. Pending prompts verify that the window still hosts the initiating view before changing focus or closing it. The [shared drag checks](../../../apps/blue-gpui/src/workbench/timeline/drag.rs) keep stale geometry and document state from committing a gesture.

The [integrated run](../rust-development/evidence.md#rust-editing-and-desktop-review) covered focus changes, replaced roots, zoom, gesture cancellation, docking and transport geometry. The [style module](../../../apps/blue-gpui/src/style.rs) retains the existing color values and 16-pixel rem baseline. This refactor has no intended visual change. No fresh matched captures, physical display or keyboard checks, audible playback or performance measurements were made. The [zoom acceptance work](../../changes/add-app-zoom/evidence.md) remains open.

## Phase 21 score headers

See [layer controls](../project-editing/evidence.md#phase-21-layer-controls) for the Electron and GPUI screenshots compared, remaining visual differences, desktop interaction tests and playback checks.

## Phase 22 score selection

The [group editing evidence](../project-editing/evidence.md#phase-22-group-edits) records the paired Electron and GPUI captures, focus rules, keyboard tests, scope of the clipboard and undo behavior.

## Phase 23 score object properties

See [object inspector checks](../project-editing/evidence.md#phase-23-score-object-properties) for matched captures, editable properties, nested selection, stale focus and the playback cancellation regression.

## Phase 24 PatternObject grids

See [pattern editing](../project-editing/evidence.md#phase-24-patternobject-grids) for the matched grid layout, history and save checks, draft settlement, stale input, constrained zoom and playback invalidation.

## Phase 25 pattern row text

See [pattern text verification](../project-editing/evidence.md#phase-25-pattern-row-text) for the comparison with Electron, keyboard, history and file response tests.

## Phase 26 pattern rows and dimensions

[Row and timing checks](../project-editing/evidence.md#phase-26-pattern-rows-and-dimensions) cover publication. The [GPUI interaction tests](../../../apps/blue-gpui/src/workbench/timeline/tests/pattern_grid/rows.rs) exercise a final removal, a blank addition, resize, save and reload, caret and selection continuity through moves, cancellation of pending playback preparation and stale mouse releases after Undo. Enter leaves the numeric field so the next arrow cannot silently change Sub.

Compared the macOS dark Electron Pulse & Line state from Phase 25 to GPUI with the same four rows, muted Bass, 100% zoom, 2× display and 1200 logical pixel width. The captures measure 2400 × 1536 and 2400 × 1602 respectively with different window chrome. The 48 × 22 inputs, 16 steps, 20-pixel cells, row colors and four equal controls match. Reduced the gap above Pattern Score by two logical pixels to expose the full fourth row at the default dock size. The GPUI dock has less blank space, slightly heavier text and small label offsets. Test playback is still separate.

## Phase 27 piano roll note movement

[Portable verification](../project-editing/evidence.md#phase-27-piano-roll-note-movement) covers the saved notes and generated CSD. The [GPUI tests](../../../apps/blue-gpui/src/workbench/timeline/tests/piano_roll.rs) use a temporary copy of the shipped example. They exercise selection, preview, single publication, playback invalidation, save, reopen, history, property drafts, stale releases, dock changes and maximum zoom.

Compared the macOS dark Electron view at `7c919c0a2` with GPUI on the first placement at beat 5. Both used 1200 logical pixels of width, 100% zoom and a 2× display. The 72-pixel pitch header, 20-pixel beat ruler, 64 pixels per beat, 15-pixel pitch rows, note rectangles, octave colors and degree 12 below 8.00 align. The renderer captures have different heights. Electron was scrolled to 8.00. GPUI centers the opening view using the lowest note. The default GPUI dock shows extra rows and slightly heavier text. A second GPUI capture after a drag showed the selected note one beat later and one scale degree higher.

The Notes view shows a read-only template and snap label plus a local beat ruler. Electron's other settings, field editor, test playback and audition remain deferred. The small dock hides secondary information to keep a pitch row usable.

## Phase 28 piano roll note resizing

Compared the running Electron editor at `403d05801` with GPUI on disposable copies of [pianoRoll.blue](../../../examples/soundObjects/pianoRoll.blue). The [portable results](../project-editing/evidence.md#phase-28-piano-roll-note-resizing) cover the persisted and generated timing. The reference sources under `packages/blue-app` and `packages/blue-data` are unchanged since that revision.

### Matched captures

On macOS in dark mode both content areas measured 1200 × 768 logical pixels at 2× display scale and 100% app zoom. Used scripted pointer events in active windows and captured the rendered content with Electron and GPUI's test support. Matched the first roll at beat 5, horizontal origin zero, 72 px pitch column, 20 px ruler, 64 px beats and 15 px rows. Hid the GPUI side dock. Compared hover, preview and release on each edge twice, with the GPUI bottom dock at 312 and 232 px and matching scroll positions of 1470 and 1528 px. The captures exclude the OS pointer. Electron reported `ew-resize` and GPUI tests checked the horizontal resize cursor and its reset.

For note 8.00, dragged x = 325 → 261, then 74 → 138. All 12 image pairs agreed on the horizontal bounds. Including borders the 13 px high note went from x = 72, width 255 to x = 72, width 191 and then x = 136, width 127. Preview and release matched in both docks. The selected white fill and gray border matched exactly. The existing idle grays differed by at most two levels per RGB channel. GPUI drew the note at y = 644 or 666, a quarter pixel above Electron. Type remains slightly heavier. GPUI retains its read-only template and snap summary, different dock tabs and more pitch rows. Electron's Properties, Override, Ruler and Test controls and field lane remain deferred. Neither view adds a visible resize handle.

Saved after the first trim. After the second, two undos restored the first save and the original four beats, then two redos restored both trims. Saved again and opened the result in a fresh GPUI process. It loaded start 1 and duration 2 with selection cleared. The [desktop tests](../../../apps/blue-gpui/src/workbench/timeline/tests/piano_roll.rs) also check one “Resize Piano Roll Note” entry per edit, dirty state at the savepoint, branching, failed publication and playback invalidation.

### Review and limits

Independent review exposed fractional zoom snap errors, ambiguous row boundaries and a release that could resize without a drag. [Geometry checks](../../../apps/blue-gpui/src/workbench/piano_roll/geometry/tests.rs) cover both sides of strict boundaries, off-grid drags, clipped notes, decimal rounding and all 26 app zoom levels. An independent sweep checked 6,604 calculations. The foreground preview keeps the scroll extent fixed until commit. Release uses the actual final position after a drag. A click with slight release drift, vertical motion or a return to press x preserves redo.

A queued edit could outlive its guards or a dock change. Delivery now consumes the pending request once and rechecks the live dock, target, focus, selection and geometry. A regression reproduced switching to Output and back before the next frame. The workbench now cancels on the switch itself. Observed blur and deactivation cancel even after focus returns. GPUI 0.3.0 exposes no intermediate focus event if programmatic blur and refocus coalesce inside one callback.

The focused GPUI suite passed 39 tests. The full suite passed 281 with three opt-in engine tests ignored. The silent offline repeat and stop test then passed separately. Desktop formatting, locked build, Clippy with and without `zoom-probe`, workspace tests and lint, 11 governance tests and strict OpenSpec checks passed. Cargo inventories matched all 34 portable and 871 desktop declarations. Lockfiles, assets, licensing scope and notice obligations are unchanged. The existing MIT data notice is retained. Device audio, physical input, embedded project scripts and performance acceptance were outside these checks.

## Phase 29 piano roll note creation and removal

Matched running Electron at `c1a94be84` and the integrated GPUI editor on disposable copies of [pianoRoll.blue](../../../examples/soundObjects/pianoRoll.blue), first placement at beat 5. Used scripted input and renderer captures in macOS dark mode, 1200 × 768 content at 2× and 100% app zoom. GPUI bottom docks of 312 and 232 px matched the Electron grid origins at vertical scroll 1470 and 1528. Compared 12 pairs across the two sizes. Shift-down on 8.00 at x = 410 drew a 63 × 13 px gray note at x = 392. Dragging to x = 474 widened it to 127 px through release. A click turned it white with a green pitch marker. Backspace restored the original pattern. No new toolbar or icons. The slight idle gray, text weight and quarter-pixel row differences and deferred settings and field lane from Phase 28 remain.

In GPUI the count progressed 11 → 12 → 11 → 12 → 11 through entry, removal, undo and redo. A window losing activation before Backspace correctly ignored it. [Integration tests](../../../apps/blue-gpui/src/workbench/timeline/tests/piano_roll/structure.rs) checked save and reopen, CSD, playback invalidation, branch after undo and selection through preceding deletions with identical notes. The [model checks](../project-editing/evidence.md#phase-29-piano-roll-note-creation-and-removal) cover the portable payload.

Independent review reproduced an early beat and a wrong pitch at exact 110% zoom boundaries, and a one-pixel click drift that could double duration. The editor now compares against the projected boundaries and requires a drag before changing the initial length. The reviewer checked 692,466 exact and adjacent positions across all zoom levels after the fix. Both pointer and keyboard submissions retain cancellation guards until delivery.

All 48 focused GPUI tests and 290 full desktop tests passed. Three opt-in tests were ignored and the silent offline engine check passed separately. Desktop format, strict Clippy with and without the zoom probe, locked build, lint and governance passed. Three Electron tests timed out during concurrent builds. All 42 tests in those files passed in isolation and the full workspace rerun passed. Both license inventories match (34 portable, 871 GPUI). No new dependencies, assets or notice changes. Physical input, device audio, embedded scripts and speed acceptance were outside these checks.

## Phase 30 piano roll group edits

Compared the running Electron reference at `35af1ca5d` with the final GPUI build on disposable [pianoRoll.blue](../../../examples/soundObjects/pianoRoll.blue) copies in macOS dark mode, 1200 × 768 at 2×, 100% app zoom and the beat-five placement. Used scripted input. The 312 px dock at scroll 1470 yielded eleven paired states. Dragging (111, 605) to (238, 646) produced the same translucent blue selection box. On release 8.00 and 8.02 turned white with green marks. Shift-click removed and restored 8.02. Dragging one beat right and one degree up moved both starts from x = 72 to 136. Trimming the left edges put both at x = 200, duration three beats. Backspace left nine notes. Select All included offscreen pitches. Four pairs at 232 px and scroll 1528 covered selection at two different beats, removal and Select All.

The grid, spacing, marker positions and selection colors agree. GPUI keeps both dragged notes above overlapping siblings so the moving edge stays visible. Electron obscures the rightmost beat under later notes. The committed overlap agrees. Existing differences in text weight, idle gray and the extra grid area for the future field lane remain. No new toolbar or icons.

Independent review found a half-step miss at 110%, an imported pitch blocking valid group motion, a release lost after an invalid preview, a pending keyboard removal surviving resize and missing Edit menu Select All routing. [Geometry](../../../apps/blue-gpui/src/workbench/piano_roll/geometry/tests/groups.rs) and [input tests](../../../apps/blue-gpui/src/workbench/timeline/tests/piano_roll/groups.rs) cover the fixes. [Branching after save](../../../apps/blue-gpui/src/workbench/timeline/tests/piano_roll/group_save.rs) preserves selection by key and the saved CSD on disk. The post-review captures matched all 15 original GPUI frames byte for byte.

All 61 focused GPUI and 303 full desktop tests passed. Of three opt-in tests, silent offline engine playback passed separately. Desktop format, strict Clippy in both configurations, locked build, workspace tests, lint and 11 governance tests passed. Both Cargo inventories match (34 portable and 871 GPUI). No new dependencies, assets or notice changes. Device audio, physical input, external project scripts and performance acceptance were outside these checks. See [portable verification](../project-editing/evidence.md#phase-30-piano-roll-group-edits).
