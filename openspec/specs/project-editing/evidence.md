# Project editing evidence

## Phase 66 Score automation assignments

At base `acb2d8747`, the MIT Blue data parameter catalog, mixer collection, line palette and Electron Score automation commands supplied the reference. [The owner inventory](../../../rust/crates/blue-data/src/project/automation/owners.rs) uses existing document keys for instruments, Track rows, channels, effects and sends. Row order follows the keyed Score walk, including nested PolyObjects. Track controls need their own row. Linked mixer controls are also available there. Disabled owners remain identifiable. Pan follows panning eligibility and stays outside the chooser.

[Assignment tests](../../../rust/crates/blue-data/tests/score_automation.rs) and [owner cases](../../../rust/crates/blue-data/tests/score_automation_owners.rs) cover source and destination membership, color, manual/fixed values, linked sends, ambiguous owners, same-name inserts, cleanup, identity reservation, collation, stale input and inverse replay. The desktop session test commits before a conflicting save, stops obsolete playback, reverses to the savepoint, redoes, saves to a new path and reopens. Existing draft and history tests cover cancellation and branch retention. [JS usage](../../../rust/js/README.md) documents the revision-bound command. Local selection and gesture state stay outside the operation.

Independent review reproduced positional payload acceptance, same-row enablement being skipped, ambiguous menu entries and Track IDs capturing dangling references. Regression cases now cover all four. Two additional reload hazards warranted conservative handling. An off-grid BSB seed snaps immediately as it would on XML read (0.41 at 0.10 becomes 0.4). Electron initially clamps the value. A disabled widget with a leftover parameter cannot silently acquire automation permission through assignment. This differs from the reference's implicit enablement on reload.

The staged `rust/dev.mjs verify` and `ui-verify` suites passed, including 55 JS tests, strict consumer types, 673 desktop tests and both desktop feature builds. The standalone export built and staged the new fixture without Electron packages. The license inventories matched 34 portable and 871 desktop declarations. The original gain study and Rust edits stay in GPL-3.0-or-later scope with the existing MIT Blue data attribution. No dependency or bundle changes.

## Ownership and identity

[ProjectDocument](../../../rust/crates/blue-data/src/project/editing.rs) owns the current project, a load identity and a revision. A successful load allocates a new identity even for identical XML or a reused prefix within one runtime. Hosts supply a fresh prefix across runtimes. History copies retain the same logical identity. Nothing about selection, drafts or history is serialized.

`score_targets` walks the score groups in document order, including nested PolyObjects, pattern rows and tracks. An opaque ID identifies a GenericScore within the loaded document. Equal labels are allowed. A [document index](../../../rust/crates/blue-data/src/project/editing/identity.rs) maps each runtime key to its parent and current position. Library definitions, clips and Live objects are outside this selection.

A draft captures `document`, `revision`, `target` and its initial text before input begins. Applying a valid patch returns an inverse at the new revision. Invalid XML text, unknown IDs, a different load or an old revision fail before changing any field. The first-score convenience call resolves through the same path. [JS](../../../rust/js/README.md) returns detached data, invalidates pending compilation on success and preserves it on rejection. The desktop history owner passes a trusted inverse to [replay](../../../rust/crates/blue-data/src/project/operation.rs). The document checks the history state before travel. Never rebase an incoming patch to bypass validation.

## Typed command rejection and history

Native callers can distinguish [edit errors](../../../rust/crates/blue-data/src/project/editing/error.rs) without comparing display strings. Public commands carry user intent and semantic labels. [Undo records](../../../rust/crates/blue-data/src/project/operation.rs) keep restoration private. The owning history checks the document before the expected history state. A foreign record and an obsolete branch produce distinct errors. Transport uses the same operation path as the other durable commands.

At the [development review](../rust-development/evidence.md#rust-editing-and-desktop-review), the [operation tests](../../../rust/crates/blue-data/tests/operations.rs) and [target tests](../../../rust/crates/blue-data/tests/targets.rs) covered refusal without mutation, replay, undo and redo. The [JS tests](../../../rust/js/index.test.mjs) cover the named-field contract. Undocumented positional arrays for text edits and their envelopes now fail. The documented payloads and error messages remain compatible. Rejection preserves revision, XML and pending generation.

## Desktop session

[ProjectSession](../../../apps/blue-gpui/src/project/session.rs) coordinates the loaded project, history, generation and [ProjectFile](../../../apps/blue-gpui/src/project/file.rs) publication. [ProjectDetails](https://github.com/kunstmusik/blue/blob/1f4bd3d7a152cd1a2019324945e553fad45f65f5/apps/blue-gpui/src/project/details.rs) renders the inspector. See the [current ownership map](../../../docs/modularization.md#rust-and-gpui-ownership).

The [GPUI project editor](../../../apps/blue-gpui/src/project.rs) owns one selected draft. Switching applies, discards or cancels. Cancel restores focus. Replies from an old prompt cannot replace newer input. The [history owner](../../../apps/blue-gpui/src/history.rs) records combined title, score and instrument changes as one semantic edit and tracks the last saved state independently of the revision counter. A new edit clears redo. Commit, undo and redo stop active playback and regenerate the display from the committed document. Selection and discarded drafts leave playback alone. A failed regeneration disables playback. The [save contract](../host-execution/evidence.md#edit-and-save-lifetime) still applies.

## Verification

Use the [disposable-copy walkthrough](../../../apps/blue-gpui/README.md#preview-and-edit-blue-projects) with [targets.blue](../../../rust/fixtures/targets.blue). Two scores named Sine Phrase start with 440 Hz and 550 Hz. Edit the second to 660 Hz. Verify the selected text, cancel, apply, undo, redo, external file conflict and save and reopen. The [rendered tests](../../../apps/blue-gpui/src/workbench/docking_test.rs) also cover late replies and playback invalidation.

- The two tested rem baselines of 14 px and 18 px produce 28 px and 36 px rows. GPUI resolves `rems(2.)` against the window once for the painted row and its hitbox. Tests select both visible row centers. There are no new device-sized controls. Keep timeline, piano roll and editor zoom independent when implementing application zoom.
- Native Rust, Node WASM and Chromium WASM compare XML and full CSD through the nested edit and reversal against TypeScript. [Offline Blue Engine renders](../csd-generation/evidence.md#verification) confirm the first phrase stays unchanged and only the second phrase sounds different.
- The locked macOS build and 23 GPUI tests passed. The unsigned app opened a 1,108 × 750 window on the disposable project and closed cleanly. Desktop inspection timed out. Interaction coverage came from automated GPUI tests. The two opt-in audio-device tests were skipped.

The behavioral references are Java [GenericScore](https://github.com/kunstmusik/blue/blob/3ca3f40579c48a023299a68130d8ab6b9e950974/blue-core/src/main/java/blue/soundObject/GenericScore.java) and the [TypeScript score reader](../../../packages/blue-data/src/sound-objects/generic-score.ts) at Blue `6836632ac`. The fixture derives from the repository's [GPL sine example](../../../rust/fixtures/sine.blue). The changes use Blue's existing GPL scope and [MIT notice](../../../rust/LICENSE-blue-data-MIT). No Java source or new runtime dependency was incorporated.

## Phase 12 score timeline

The [native projection](../../../rust/crates/blue-data/src/project/score/timeline.rs) and [WASM consumer](../../../rust/js/README.md) return detached groups and layers. The [keyed walk](../../../rust/crates/blue-data/src/project/score/nodes.rs) used by `scoreTargets()` preserves identity independently of display order. Nested PolyObjects retain local start and duration in beats, including time coordinates resolved through the existing project context. No playback or XML generation is needed. Pattern slots show their sources once and audio clips contribute counts. The projection omits the sound object library, Live and clips outside the score.

The [Java view](https://github.com/kunstmusik/blue/blob/3ca3f40579c48a023299a68130d8ab6b9e950974/blue-ui-core/src/main/java/blue/ui/core/score/layers/soundObject/views/SoundObjectView.java) and [Electron geometry](../../../packages/blue-app/src/renderer/components/workbench/panels/score/layer-groups/score-time-canvas-geometry.ts) at Blue `d88265794` use beat-based placement. Compare authored positions and colors through the [live TypeScript reference](../../../rust/parity/project-suite.mjs) for nested equal names, a muted track with audio, pattern rows, musical meter, frame conversion and enabled tempo. The [GPUI timeline](../../../apps/blue-gpui/src/workbench/timeline.rs) uses the authored color as an edge strip and a visible minimum marker for very short objects. Its independent magnification and local navigation live with the dock tab. The ruler adapts to the score extent. One-pixel grid separators carry no input. Ruler labels and objects use absolute positions from the same origin to avoid rounding drift at fractional app zoom. Overlapping blocks and minimum-width markers stack vertically within one layer. No additional layers enter the document.

[Interaction tests](../../../apps/blue-gpui/src/workbench/timeline/tests.rs) exercise painted block centers, local navigation, fractional zoom at a distant tick, overlapping PolyObjects, opening a hidden inspector only on acceptance, cancel, discard, apply, undo, redo, save and recovery from CSD errors. Title, score and instrument text changes leave placement and object names fixed. The later placement and structural commands refresh the snapshot and reconcile navigation and target identity. See the Phase 19 and 20 results below.

`pnpm rust:verify` passed the native, Node and Chromium comparisons on 77 unique original projects across 134 paths and canonical reloads. Portable realtime and disk generation remained at 27 of 77 without hosts. The offline Blue Engine comparison verified identical nested phrase edits with the first two seconds unchanged. No project commands or execution permissions were added.

## Phase 13 Orchestra

[Java GenericInstrument](https://github.com/kunstmusik/blue/blob/3ca3f40579c48a023299a68130d8ab6b9e950974/blue-core/src/main/java/blue/orchestra/GenericInstrument.java) reads and writes the body as `instrumentText`. The [TypeScript model](../../../packages/blue-data/src/instruments/generic-instrument.ts) and [Electron editor](../../../packages/blue-app/src/renderer/components/workbench/panels/orchestra/GenericInstrumentEditor.tsx) at Blue `d88265794` distinguish the body from globals and opcodes. This is original GPL-3.0-or-later work under the existing Blue data and GPUI notices with no added dependencies or Java source.

[Instrument targets](../../../rust/crates/blue-data/src/project/editing.rs) identify assignments by document and runtime key in a separate namespace. Display names, arrangement IDs and enabled state are projections. Only a GenericInstrument supplies editable text. The optional instrument change includes its own target and coexists with the earlier JSON edit shape. Validate all target identities, revisions and XML characters before swapping any fields. [Native tests](../../../rust/crates/blue-data/tests/instrument_targets.rs) include forbidden characters, stale and foreign IDs, scripts and whitespace fidelity. The [binding tests](../../../rust/js/index.test.mjs) exercise detached reads and pending compilation.

The [shared draft](../../../apps/blue-gpui/src/project/draft.rs) owns one revision and the selected score and instrument buffers. The [Orchestra dock](../../../apps/blue-gpui/src/workbench/orchestra.rs) observes that draft. Layout and zoom changes retain the editor. Applying and saving the same body preserve its caret and local undo stack. Invalid edits report a diagnostic even with Project details hidden. A selection change, save picker or close confirmation checks both revision and buffer values before accepting an answer. A committed body edit stops the current run and updates the generated CSD. [GPUI tests](../../../apps/blue-gpui/src/workbench/orchestra_test.rs) exercise same-name assignments, a disabled script, stale dialogs, invalid input, cancellation, combined undo, redo and save/reopen on disposable copies. Try the [starter walkthrough](../../../apps/blue-gpui/README.md#edit-an-instrument) to audition the change.

The [combined case](../../../rust/parity/orchestra4.mjs) compares the second of two identically named assignments plus a score and title edit against TypeScript. Native Rust, Node WASM and Chromium WASM passed 318 XML and 193 CSD cases per target, with all 77 distinct originals and canonical copies loading across 134 paths. [Offline Blue Engine](../../../rust/parity/audio.mjs) rendered the edited TypeScript, native and Node WASM CSDs to identical, non-silent PCM distinct from the original. The 68 desktop tests passed. The locked macOS build, both Clippy configurations and two isolated relaunches passed. On macOS, the native workbench showed the starter timeline, accepted the octave edit via Cmd+Enter, restored the generated CSD on undo and reapplied it on redo. Cmd+S and Cmd+O exercised the native save and open dialogs on a temporary file. The reopened body and saved XML both contained `p4 * 0.5`. The two opt-in audio-device checks and physical keyboard and display acceptance remain manual. Instrument creation, routing, global code, specialized editors and external-command permissions remain outside this change.

## Phase 14 docked score editor

[Java GenericScoreEditor](https://github.com/kunstmusik/blue/blob/3ca3f40579c48a023299a68130d8ab6b9e950974/blue-ui-core/src/main/java/blue/soundObject/editor/GenericScoreEditor.java) and the [Electron code editor](../../../packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/CodeBackedScoreObjectEditor.tsx) at Blue `d88265794` give score text a dedicated Csound editor. The [GPUI panel](../../../apps/blue-gpui/src/panels.rs) observes the existing project draft and uses the existing Tree-sitter grammar. Changes still cross the Apply or Save boundary. The panel is absent when there is no editable phrase. No portable format, API, runtime, licensing or dependency changes.

The draft retains text and selection across zoom, tab moves and layout reset. Committing a score text change retires its buffer, transfers selection and scroll for the same phrase and starts a new local undo history. Older writes cannot affect it. Project undo and redo cross that boundary. A cancelled selection leaves hidden docks alone. Accepted selections reveal the editor by panel identity, even after a move.

[GPUI tests](../../../apps/blue-gpui/src/workbench/score_editor_test.rs) cover Output, moved and hidden panels, equal names and equal text, savepoints, undo, redo, unavailable targets and unwrapped columns. The constrained-window checks move from 100% to 300% and down to 50%, including 480 × 510 at 300%. The viewport uses the measured gutter and visible bounds to reveal the caret on reflow or refocus. A vertically offscreen line needs one more layout for its horizontal position. A 101-line case covers returning to the last column after an unfocused resize. Ordinary scrolling does not trigger this correction.

On macOS at 100%, the starter displayed all five notes beneath its timeline with aligned p-fields. Selecting the Sine Melody block from Output revealed the editor and accepted immediate keyboard input. Applying `i1 0 4 329.63` showed a four-beat note in Generated CSD. Undo restored the five original notes. This walkthrough used no audio device. Full physical zoom and display checks remain in the open zoom change.

## Phase 15 render range

[TimeBar](https://github.com/kunstmusik/blue/blob/3ca3f40579c48a023299a68130d8ab6b9e950974/blue-ui-core/src/main/java/blue/ui/core/score/TimeBar.java) and [TimeState](https://github.com/kunstmusik/blue/blob/3ca3f40579c48a023299a68130d8ab6b9e950974/blue-core/src/main/java/blue/score/TimeState.java) define root-only selection and snap. Compare [Electron's tempo map](../../../packages/blue-data/src/time/tempo-map.ts) at `b66af5504` and [the transport checks](../../../rust/crates/blue-data/tests/targets.rs). The score panel's time and sample grids use its first authored BPM. Frame snapping follows the project clock. The render clock integrates beat duration. AUTO uses the visible beat width at local magnification, independent of app zoom. The playhead supports the project map and a standalone numeric Global Score tempo table when the project map is disabled. It does not interpret arbitrary Csound expressions or multiple score sections to reconstruct a clock.

[ProjectDocument](../../../rust/crates/blue-data/src/project/transport.rs) projects the range, marker beats and score end. The last placed pattern trigger and track audio clips contribute to the end even though the editor displays pattern sources and clip counts. Clicking the ruler sets an open end. Loop, marker jumps, rewind and a completed selection each use one validated inverse in [ProjectHistory](../../../apps/blue-gpui/src/history.rs). Legacy equal endpoints remain serializable and behave as open for rendering and display. No XML migration was needed. A stale patch, an unresolved draft or a cancelled drag cannot commit. [Timeline](../../../apps/blue-gpui/src/workbench/timeline/ruler.rs) owns the preview and edge scrolling. Release, blur, cancellation, revision or scale changes and teardown release the gesture.

`pnpm rust:verify` passed on native Rust, Node WASM and Chromium WASM with 318 XML, 193 CSD, 192 playback and Blue Live pairs, 30 runtime pairs, 114 standalone and 14 host comparisons per target. The [WASM exercise](../../../rust/parity/exercise.mjs) rejects malformed and stale transport edits and compares reload and undo. The offline audio suite passed. [GPUI gesture tests](../../../apps/blue-gpui/src/workbench/timeline/tests.rs) cover both scroll directions, Shift, Escape, nested views, initial reveal, Follow and local zoom. See [desktop evidence](../desktop-workbench/evidence.md#phase-15-project-transport) for Csound behavior and remaining limits.

## Phase 17.75 stable project targets

The [keyed walk](../../../rust/crates/blue-data/src/project/score/nodes.rs) supplies authored placements, editable text and timeline projections. Keys identify a placement independently of its name, sibling order and referenced definition. A new load allocates a new document identity. A failed load leaves the previous identity and revision valid. Neither keys nor reverse lookups enter XML. Existing consumers still receive the detached timeline shape.

The [native tests](../../../rust/crates/blue-data/src/project/score/nodes/tests.rs) swap equal-name GenericScore siblings and use the pre-swap second key to edit just that phrase. Separate fixtures check nesting, removal and restoration, duplication of descendants, key exhaustion and changing instrument numbers. These use private structural fixtures. Public structural commands are a separate change.

`pnpm rust:verify` checked native Rust, Node and Chromium WASM against the existing TypeScript references. All 134 paths (77 distinct originals) loaded both directly and after canonical reload. Full realtime and disk generation matched the per-project manifest for 27 distinct successes and the pinned first diagnostic for the other 50. Each backend passed the 14 host comparisons.

## Phase 17.75 typed operations and undo

[ProjectOperation](../../../rust/crates/blue-data/src/project/operation.rs) validates the target and revision before publishing a change. An accepted combined edit produces one inverse. The session refreshes affected text lists, advances the transport snapshot and invalidates the old generated result. A validated no-op leaves playback, redo and the revision alone. Earlier raw text and transport bindings retain their revision behavior, including the exact inverse for signed zero.

A history state identifies a revisitable savepoint independently of the increasing public revision. Every undo issues a new private redo ticket and records the next ticket in its inverse. A new edit clears the ticket. Returning to the fork cannot restore an abandoned branch. The existing JS contract exposes no trusted replay capability.

[Transaction tests](../../../rust/crates/blue-data/tests/operations.rs) cover partial validation failure, divergent clones, multi-step undo and redo, retained inverses across a branch and the legacy patch contract. Ran `pnpm rust:verify`, `pnpm rust:ui:test`, both desktop Clippy variants, the bundle, zoom restart probe and the offline repeat/stop test. The TypeScript reference and example outcomes were unchanged.

## Phase 18 project markers and snap

The Electron baseline at `8c5fb47b6` uses [ScorePanel](../../../packages/blue-app/src/renderer/components/workbench/panels/ScorePanel.tsx), [MarkersBar](../../../packages/blue-app/src/renderer/components/workbench/panels/score/MarkersBar.tsx) and [ScoreToolbar](../../../packages/blue-app/src/renderer/components/workbench/panels/score/ScoreToolbar.tsx). Compare an isolated copy of the starter score with BBT and TIME rulers, a cue at beat 2 and Beat snap enabled. Direct frame captures from Electron and GPUI on macOS at 1200 logical pixels wide, 2× scale, 100% zoom and dark theme place the cue at x=412. Both use 20-pixel marker and ruler rows, an amber flag with black text, a 28-pixel toolbar and right-aligned split Snap control. Kit's tab strip shifts the score up by three pixels. The details dock narrows the available canvas. The desktop keeps local zoom buttons and only exposes implemented modes and settings. The native font rendering is slightly heavier. The captures used temporary render fixtures with the applications' own rendering APIs.

[Timeline](../../../apps/blue-gpui/src/workbench/timeline/markers.rs) owns a transient marker gesture, bound to the current document, revision, authored source index and axis. Release commits once. Escape, interrupted capture, zoom and a superseding command discard stale movement. The first click away from a name finishes the rename. Save, Save As, undo, close and quit settle an inline name before acting. A pending project draft blocks marker edits. The Rust document retains unresolvable markers in the original list. Only resolved ones have timeline positions.

The [marker fixture](../../../rust/parity/markers18.mjs) exercises all grid values, marker edits and canonical reload against live TypeScript XML and realtime and disk generation on native Rust, Node and Chromium WASM. The [model tests](../../../rust/crates/blue-data/tests/markers.rs) verify exact typed undo and rejection. [Desktop tests](../../../apps/blue-gpui/src/workbench/timeline/tests.rs) cover gestures, rename and save, interrupted edits, playback invalidation and history. Ran `pnpm rust:verify` and `pnpm rust:ui:test` with the locked desktop builds, both Clippy configurations, zoom restart probe and offline repeat check.

## Phase 19 move and resize

Compared the Phase 18 starter fixture again at 1200 logical pixels, dark theme,
100% zoom and 2× scale. Electron's [ScoreObjectBar](../../../packages/blue-app/src/renderer/components/workbench/panels/score/bar-renderers/ScoreObjectBar.tsx) and [palette](../../../packages/blue-app/src/renderer/components/workbench/panels/score/bar-renderers/color-utils.ts)
define the label, bevel, gradient and selected colors. Both direct frame captures
show the four-beat gray phrase at x=212–612 in a 22-pixel row with its label at
x=218. GPUI uses the same authored color before a selection, and keeps type
and duration in the tooltip. The existing dock, tab height, native font rendering
and local zoom buttons differ. Layer control buttons are still outside scope.

[Timeline](../../../apps/blue-gpui/src/workbench/timeline/placement.rs) owns one press and
its focus, window and Escape subscriptions. Passing five logical pixels starts
a local preview. Layout packs overlaps from the preview, including when a resize
covers a sibling. Release in the viewport can submit one operation. A changed
document, navigation, zoom, lost focus, missed button or interrupted capture
discards stale geometry. A blocked press preserves draft focus. The session
invalidates playback and the keyed timeline refreshes on a committed edit or
history travel. Nested pattern sources remain outside the gesture path.

[Parity](../../../rust/parity/placement19.mjs) uses live TypeScript time
converters and project XML, timeline and realtime and disk CSD outputs, including
a reload, on native Rust, Node and Chromium WASM. It exercises an equal-name
sibling. The Rust model retains the placement slot on move and computes duration
from the resolved left edge to preserve the opposite edge within time precision.
Electron's move patch can append to the layer and its resize handler uses the
pointer start before rounding. These intentional differences protect ordering
and authored geometry. [Native tests](../../../rust/crates/blue-data/tests/placement.rs)
also cover ramped clocks, musical rounding, mixed tracks and exact undo.
[GPUI tests](../../../apps/blue-gpui/src/workbench/timeline/tests/placement_tests.rs) cover both
grips, nesting, interruption, overlap, a pending draft and extension beyond
beat 654. Verification uses `pnpm rust:verify`, `pnpm rust:ui:test`, both
desktop Clippy builds, the restart probe and an offline playback loop.

## Phase 20 create, duplicate and remove

The primary reference is Electron at `8c5fb47b6`. See [score menus](../../../packages/blue-app/src/renderer/components/workbench/panels/score/layer-groups/ScoreTimeCanvasContextMenus.tsx),
[canvas](../../../packages/blue-app/src/renderer/components/workbench/panels/score/layer-groups/ScoreTimeCanvas.tsx)
and [snap rules](../../../packages/blue-app/src/renderer/components/workbench/panels/score/snap-grid-utils.ts).
Creation floors to the grid. Motion still uses nearest. The desktop offers
one layer-local Duplicate in place of the full clipboard workflow. Remove is
menu-only so text editing retains its keys. The right-click highlight is
transient to preserve the previous editor and caret if dismissed.

Reproduced with the starter score and Phase 18 rulers, shortening the melody
to three beats and duplicating it once through the Node WASM bindings. Opened
the resulting XML in both applications. Captured direct frames at 1200 logical
pixels, 100% zoom and 2× display scale. The bars meet at x=512 and span x=212–812
in both. Compared an object menu opened at (320, 198) in each renderer.
The desktop uses Electron's dark menu and highlight colors, a white selected
outline and a divider before Remove. The Kit menu fits its two implemented
commands. Its spacing, font weight and the surrounding dock layout differ.

[Timeline](../../../apps/blue-gpui/src/workbench/timeline/structure.rs) binds each menu
to one document, revision, navigation path and viewport. Following pauses
during the popup. Scroll, navigation, scale, lost trigger, a competing draft
or stale revision invalidate its choices. [Draft reconciliation](../../../apps/blue-gpui/src/project/draft.rs)
retains one dock panel, selects added and restored IDs, and detaches deleted
buffers. Removing the selected phrase falls back to a surviving phrase or
the non-writable empty state. Menu commands use the same history, generation
invalidation and player stop path as other project edits.

[Native tests](../../../rust/crates/blue-data/tests/structure.rs) check exact
keys through history, abandoned branches, clip order and safe nesting.
[Session tests](../../../apps/blue-gpui/src/project/session.rs) verify that a
duplicate exceeding the node budget cannot overwrite the saved file.
The same 90,000-processor case rejected WASM export until removal.
The save guard checks XML syntax and reader limits. Semantic round trips are
covered separately by [live TypeScript parity](../../../rust/parity/structure20.mjs)
for creation, duplication, editing, removal and reload, including timeline,
XML, realtime and disk CSD. [Menu tests](../../../apps/blue-gpui/src/workbench/timeline/tests/structure_tests.rs)
and [editor tests](../../../apps/blue-gpui/src/workbench/score_editor_test.rs) cover
pointer and keyboard selection, stale prompts, follow, focus, first and last
phrases, history and file reopening.

Ran `pnpm rust:verify`, `pnpm rust:ui:test`, both desktop Clippy builds, the
macOS bundle, the zoom restart probe and the silent engine loop. Native, Node
and Chromium WASM each passed 321 XML and 196 CSD cases. All 134 example paths
loaded before and after canonicalization. The unchanged host-free generation
manifest covers 27 successful distinct originals and 50 first diagnostics.
Workspace tests and lint passed. Physical-device audio and controlled timing
remain separate.

## Phase 21 layer controls

The [layer edit tests](../../../rust/crates/blue-data/tests/layers.rs) and [portable comparisons](../../../rust/parity/layers21.mjs) exercise revision-bound keys, same-name nested layers, original height forms, historic alpha, new phrase defaults, mixed clips and event versus mixer mute and solo. A linked track follows its channel. An unlinked track in Audio mode rejects an edit. A bus keeps its own name. Until the mixer editor can repair routing, a rename that would gain or lose a legacy name-based route is refused. Both collision directions preserve revision, XML and CSD.

The [desktop gestures](../../../apps/blue-gpui/src/workbench/timeline/tests/layer_tests.rs) and [session tests](../../../apps/blue-gpui/src/workbench/score_editor_test.rs) check rename, color, resize at app zoom, cancellation, undo, redo, save state and obsolete playback. A blocked drag on three overlapping phrases keeps the authored 22 pixels. Moving their visible edge from 54 to 64 pixels commits once. Undo restores 22. Shrinking the bottom row keeps the scroll origin during preview. Review also caught an unreleased slider consuming redo and overlapping slider labels.

At reference revision `823e164ac`, the Electron [panel](../../../packages/blue-app/src/renderer/components/workbench/panels/ScorePanel.tsx) and [pattern header](../../../packages/blue-app/src/renderer/components/workbench/panels/score/PatternLayerHeader.tsx) informed the [GPUI controls](../../../apps/blue-gpui/src/workbench/timeline/layer_controls.rs). Matched renderer captures used the same disposable project with two phrases each on Layer 1, muted Bass and solo Keys. macOS, dark theme, 1200 × 800 logical window, 2× display, 100% app zoom. Both render 22, 44 and 55 pixel rows. Swatch, M, S and phrase starts align at x=93, 112, 133 and 212. Both show amber mute and green solo with dark text. The Kit tab strip places the score a few pixels higher, text weights differ slightly and the inspector reduces visible width. Processor and automation editors and multi-row height commands are still absent. The Kit color popover uses the same preset, HSL and hex choices with native input controls. Verified the open popover after widening its label column.

`pnpm rust:verify` passed on native, Node WASM and Chromium WASM with 324 XML, 199 CSD, 198 playback and Blue Live pairs, 30 runtime pairs and 114 resource cases per target. All 134 paths loaded, including canonical reload. Portable generation stayed at 27 of 77 distinct originals and 46 of 134 paths. The desktop suite passed 200 tests with three ignored. The ignored offline playback test passed separately. Desktop format, both Clippy configurations, build, bundle, notice check, workspace tests, lint, governance and both license inventories passed. No physical-input, audible or performance acceptance claim.

## Phase 22 group edits

The [portable tests](../../../rust/crates/blue-data/tests/selection.rs) exercise reverse and adjacent transfers, clip gaps, nested scopes, FRAME and SECONDS fields, detached paste, branch rejection, malformed wire shapes, historical input and atomicity. The [differential exercises](../../../rust/parity/selections22.mjs) compare sound layers, mixed tracks with an audio clip and a 2.125 beat move in BBF and BEATS. After each move, cut, paste and reload, compare the authored XML and generated CSD against the live TypeScript model. The same offset can round differently in different authored units. No change to the existing XML format.

Independent review exercised 765 mixed-track move combinations through the Node binding. It also found two malformed paste paths. Omitted score text previously inserted example notes. A copied processor chain can be deeper than the default phrase. The document now checks the required canonical fields and the destination depth before allocation. Explicit empty score text still works. A rejected paste preserves XML, revision and redo.

The [desktop tests](../../../apps/blue-gpui/src/workbench/timeline/tests/selection_tests.rs) exercise Shift-click, marquee, group drag, interrupt and undo, clipboard coordinates, overlap at maximum scroll and editor focus. The [workbench tests](../../../apps/blue-gpui/src/workbench/score_editor_test/selection.rs) add savepoints, stale events, pending drafts and replay after cut. A drag on an unrelated phrase retargets Delete. Undo after a blank click and paste restores the previously open editor even with no canvas selection. A selection or copy alone leaves audio and history untouched. The clipboard is local to the project window. Only placed GenericScores participate.

At reference revision `9d542943a`, compared the Electron [score surface](../../../packages/blue-app/src/renderer/components/workbench/panels/score/layer-groups/ScoreTimeCanvas.tsx) and [clipboard translation](../../../packages/blue-app/src/renderer/components/workbench/panels/score/layer-groups/score-clipboard-utils.ts) with the desktop. Captured both running renderers on macOS in dark theme at 1200 × 800 logical pixels, 2× display, 100% zoom. A click on the first Sine Melody phrase and a Shift-click on the second gave both bars the same white borders, dark interiors and pale bottom edges in the visible score area. The small vertical tab-strip offset, text weight and dock width differences from Phase 21 remain. GPUI still gives a plain single click to the score editor and Shift-drag bypasses snap.

`pnpm rust:verify` passed native, Node WASM and Chromium WASM with 327 XML, 202 CSD, 201 playback and Blue Live pairs, 30 runtime pairs, 114 resources and 14 host CSD cases per target. The 134 example paths still load and 46 generate without hosts (27 of 77 distinct projects). All 19 JS wrapper tests passed. The desktop suite passed 209 tests with three ignored. The offline engine test ran separately. Desktop formatting, both Clippy builds, bundle notices, workspace tests, lint, governance, license inventories and strict OpenSpec checks passed. No physical-device, audible or performance acceptance claim.

## Phase 23 score object properties

The [portable cases](../../../rust/crates/blue-data/tests/object_properties.rs) and [live TypeScript comparison](../../../rust/parity/object-properties23.mjs) cover placed GenericScores, groups and nested edits, XML reload, CSD, stable identities, units, repeat behavior and invalid inputs. PolyObject time behavior and repeat are editable using the model's existing semantics even though Electron's inspector filters them out for this class. Parity compares native and JS numbers by value. Strict wire checks reject object-shaped behavior values and malformed clock fields. At 24 fps, entering frame 2 gives 84 ms and displays frame 2 again.

The [properties tests](../../../apps/blue-gpui/src/workbench/properties/tests.rs) and [workbench tests](../../../apps/blue-gpui/src/workbench/timeline/tests/object_properties.rs) cover group selection, nested edits, dock restoration, text focus and stale completion. Stop cancels preparation even when the duration field is invalid. The view discards detached draft state and never redirects a delayed edit to a new selection.

Matched dark macOS captures use a 1200 × 800 window at 2× and 100% zoom. Select Sine Melody in the Phase 21 project, open Score Object Properties and widen Electron's right dock to 310 logical pixels to match GPUI. The field order, calculated end, behavior and repeat controls agree. GPUI has slightly heavier type and the fields sit about four pixels lower. The note processor editor remains deferred.

`pnpm rust:verify` passed native, Node WASM and Chromium WASM with 328 XML, 203 CSD, 202 playback and Blue Live pairs, 30 runtime pairs, 114 resources and 14 host CSD cases per target. All 20 wrapper tests passed. All 134 example paths load and 46 generate without hosts (27 of 77 distinct projects). Desktop tests passed 218 with three ignored, plus a separate offline engine run. Format, Clippy, builds, bundle notices, workspace tests, lint, governance, license inventory and strict OpenSpec checks passed. No physical display, audible playback or speed acceptance claim.

## Phase 24 PatternObject grids

The [native tests](../../../rust/crates/blue-data/tests/pattern_grid.rs) and [live TypeScript comparison](../../../rust/parity/pattern-grid24.mjs) read the bundled [PatternObject project](../../../examples/soundObjects/patternObject.blue) in place. Enabling step 1 of row 0 in Pattern C adds exactly one snare at beat 28.25 in realtime and disk CSD. Muting the row removes it. Undo, redo, XML reload, nested and track targets, malformed cells, repeated cells, mixed batches, ineligible pattern group sources and a stable redo branch are covered. The fixture aligns the legacy mixer's missing panning IDs once in serialization order, preserves authored volume IDs and checks the mapping across the edit sequence.

[Workbench scenarios](../../../apps/blue-gpui/src/workbench/timeline/tests/pattern_grid.rs) cover unsaved score text, invalid field navigation, a pattern without a GenericScore, history, playback cancellation, save, reopen and cancelled gestures. [Geometry tests](../../../apps/blue-gpui/src/workbench/pattern_editor/grid.rs) check fractional zoom, diagonal retracing and large dimensions. Independent review exercised 300 additional Node edits. Review regressions reproduced a mute release landing on the revision after Undo and a grid collapsing to zero height at 300% zoom. Key button state by placement and revision, check the painted frame and retain a scrollable minimum. A premature grid click now settles a layer or marker rename. Back waits for inspector validation.

For the macOS visual check use the Phase 21 disposable example with Pattern C in place of the first Sine Melody. Select Pulse and show the bottom editor at 1200 × 800, dark theme, 2× scale and 100% zoom. Expand Electron's bottom dock to show all four rows. The ruler begins at 212 logical pixels, with 20-pixel cells, 15-pixel faces and 16-pixel mute buttons in both apps. The Kit tabs, font weight and dock heights differ. Row structure, text, dimensions and the separate Test command are deferred.

`pnpm rust:verify` passed 329 XML and 204 CSD cases, 202 playback and Blue Live pairs, 30 runtime pairs, 114 resources and 14 host CSD comparisons each on native Rust, Node WASM and Chromium WASM. All 21 JS wrapper tests passed. All 134 paths and 77 distinct originals load before and after canonicalization. With external hosts disabled, 46 paths and 27 distinct projects generate CSD. Desktop tests passed 228 with three ignored and a separate offline engine check. Formatting, both Clippy builds, packaging and notices, workspace tests, lint, governance, license inventories and strict OpenSpec checks passed. No audible, physical-device or speed acceptance claim.

## Phase 25 pattern row text

The [native tests](../../../rust/crates/blue-data/tests/pattern_grid.rs) and [TypeScript comparison](../../../rust/parity/pattern-grid24.mjs) rename a row and edit the notes of Pattern C. The rename changes XML alone. In the two CSD profiles the multiline edit changes the amplitude at beat 29 from 90 to 91 and adds an i2 event at 29.125. XML escaping and whitespace survive reload. Malformed Csound remains editable and undo recovers a playable project. Independent review also checked 48 Node round trips and 24 rejections.

[Desktop tests](../../../apps/blue-gpui/src/workbench/timeline/tests/pattern_grid/text.rs) exercise Enter with and without a selection, multiline input, Escape, row and object switches, focus, undo, playback cancellation, save, reopen, close and stale file replies. Compare the current input to its pristine displayed value so the single-line widget cannot silently rewrite an existing tab or newline in a row name. A pending duration error blocks text entry. Check revision and focus ownership before acting on delayed events. A draft must not consume Redo.

The macOS dark captures use the same four-row pattern and dock widths as Phase 24 at 1200 × 800, 100% zoom and 2× scale. Set the first name to Pulse & Line with two i1 events. The field is 112 × 22 logical pixels and the score begins at x=12 in both apps. The Kit text weight and editor height differ. GPUI groups a field edit into one undo step and opens the list input on double-click. Electron's list uses an always-present input.

On native Rust, Node WASM and Chromium WASM, `pnpm rust:verify` passed 330 XML, 205 CSD, 202 playback and Blue Live pairs, 30 runtime pairs, 114 resource and 14 host CSD cases per target. All 22 JS wrapper tests passed. The 134 paths and 77 distinct examples still load. Without external hosts, 46 paths and 27 distinct projects generate CSD. The desktop suite passed 237 tests with three ignored, plus a separate offline engine check. Formatting, Clippy with and without the zoom probe, bundle notices, workspace tests, lint, governance, license inventories and strict OpenSpec checks passed. No audible, physical hardware or speed acceptance claim.

## Phase 26 pattern rows and dimensions

The [native tests](../../../rust/crates/blue-data/tests/pattern_grid.rs) cover whole-row payloads, inverse positions, removed steps, empty and imported grids, allocation and XML depth limits. A move between distinct positions advances history even if two rows have identical content. Returning to the same position leaves history alone. The [TypeScript comparison](../../../rust/parity/pattern-grid24.mjs) exercises both cases along with resizing, canonical reload and realtime and disk generation. Restoring displaced values needs no new project metadata.

On native Rust, Node WASM and Chromium WASM, `pnpm rust:verify` passed 332 XML, 207 CSD, 202 playback and Blue Live pairs, 30 runtime pairs, 114 resource and 14 host CSD cases per target. All 23 JS wrapper tests passed. The 134 paths and 77 distinct examples still load. Without external hosts, 46 paths and 27 distinct projects generate CSD. The desktop suite passed 243 tests with three ignored, plus a separate offline engine check. Formatting, Clippy with and without the zoom probe, bundle notices, workspace tests, lint, governance, license inventories and strict OpenSpec checks passed. No audible, physical hardware or speed acceptance claim.

## Phase 27 piano roll note movement

The [native cases](../../../rust/crates/blue-data/tests/piano_roll/main.rs) and [live TypeScript checks](../../../rust/parity/piano-roll27.mjs) use the original [piano roll example](../../../examples/soundObjects/pianoRoll.blue) and a transposed variant. The three same-name placements retain distinct identities. Moving one note in the roll starting at beat 5 changes exactly one event in both profiles. Its local start of 0.5 maps to beat 5.375 after scaling. Compare the entire XML, detached notes, load diagnostics and complete CSDs again after canonical reload. The comparison aligns only the known generated mixer parameter identifiers. It leaves authored IDs unchanged.

The shared [score traversal](../../../rust/crates/blue-data/src/project/score/nodes.rs) excludes pattern sources from the same three placed-object editors. Checked nested layers and tracks, MIDI boundaries, signed starts, historical coordinates, custom fields, stale and invalid requests, no-ops, exact undo and redo. The JS wrapper cancels compilation only after a successful change.

Independent review uncovered two compiler discrepancies. The [piano roll compiler](../../../rust/crates/blue-data/src/project/score/piano.rs) preserves the terminal degree in PCH when a negative transposition wraps exactly, and computes an exact integral octave power before taking its reciprocal where representable. Compared 752 moves on each of native Rust and Node WASM against live TypeScript after the fixes. Both CSD profiles matched for all pitches on the example scale, two transposed PCH sweeps and a MIDI sweep. The permanent differential tests cover both regressions on all three targets.

On native Rust, Node WASM and Chromium WASM, `pnpm rust:verify` passed 334 XML, 209 CSD, 202 playback and Blue Live pairs, 30 runtime pairs, 114 resource and 14 host CSD cases per target. All 24 JS wrapper tests passed. The 134 paths and 77 distinct examples still load. Without external hosts, 46 paths and 27 distinct projects generate CSD. The desktop suite passed 256 tests with three ignored, plus a separate offline engine check. Formatting, Clippy with and without the zoom probe, bundle notices, workspace tests, lint, governance, license inventories and strict OpenSpec checks passed. No audible, physical hardware or speed acceptance claim.

## Phase 28 piano roll note resizing

At the Phase 28 baseline `ae130ebaa`, the [placed piano roll fixture](../../../examples/soundObjects/pianoRoll.blue) uses a 13-degree scale. The first placement starts at beat 5 and fits eight local beats into six score beats. The [live TypeScript comparison](../../../rust/parity/piano-roll27.mjs) checks all three rolls, diagnostics, canonical XML and complete realtime and disk CSD, including reload after each trim. The generated mixer parameter ID normalization is unchanged.

| Edit to note 8.00 | Local start, duration | Score start, duration | Changed events per profile |
| ----------------- | --------------------- | --------------------- | -------------------------- |
| Original          | 0, 4                  | 5, 3                  | 0                          |
| Trim right        | 0, 3                  | 5, 2.25               | 1                          |
| Then trim left    | 1, 2                  | 5.75, 1.5             | 1                          |
| Extend original   | 0, 12                 | 5, 6                  | 11                         |

Independent review found that successful resizes all targeted index 0. A separate case now trims index 1 and checks the 784.87674 Hz event. The extension case checks all 11 event changes independently of the full reference comparison. The placement duration stays at six beats, so the second chord moves from beat 8 to 7 and the other notes last two beats. No fixture, example hash or generation baseline changed.

[Native tests](../../../rust/crates/blue-data/tests/piano_roll/main.rs) cover exact inverse replay, nested fields and overrides, restoring a historical zero duration, saving and reloading a start of −0.25 with duration 1/64, and rejecting malformed, stale, nonfinite and collapsed edits. [JS tests](../../../rust/js/index.test.mjs) cover the raw WASM call and wrapper. Only a committed change cancels pending compilation. [Desktop verification](../desktop-workbench/evidence.md#phase-28-piano-roll-note-resizing) covers history across saves, branching, failed publication and playback invalidation.

All nine native piano roll tests passed. The focused `placed PianoRoll` run passed nine XML and nine CSD comparisons per target, including six placed-roll cases and three prerequisites. In `pnpm rust:verify`, native Rust, Node WASM and Chromium WASM each passed 69 timing, 338 XML, 213 CSD, 202 playback and Blue Live pairs, 30 runtime pairs, 114 standalone resource and 14 host CSD checks. All 25 JS tests passed. Original and canonical reloads still accept 134/134 paths (77/77 distinct projects). Without external hosts, 46 paths (27 distinct projects) generate both CSD profiles.

## Phase 29 piano roll note creation and removal

At `c1a94be84`, note movement and resizing addressed ordered notes at a captured revision. The [identity index](../../../rust/crates/blue-data/src/project/editing/identity.rs) now carries a compact sequence of note keys with each placement. The [edit](../../../rust/crates/blue-data/src/project/score/piano/editing.rs) appends a fresh note or detaches the original event, slot and key. Native callers can obtain the keys separately. XML and the WASM projection do not contain them.

The [native suite](../../../rust/crates/blue-data/tests/piano_roll/main.rs) passed 15 tests covering typed rejection, field order, defaults, overrides, identical notes, empty rolls, stale edits, exact replay and allocation on an undo branch. The [live TypeScript comparisons](../../../rust/parity/piano-roll27.mjs) use the original thirteen-degree roll and disposable field variants. They check the canonical XML, diagnostics, ordered notes, both CSD profiles and reload for each operation. Adding 10.00 at local beat 2 for one beat produced a single new event at 6.5 for 0.75 beats. Removing note 5 removed its 609.11118121882 Hz event with the overridden fields. Independent review also compared 140 successive add and remove operations against TypeScript and found a separate [discrete field issue](../project-xml/evidence.md#phase-29-discrete-piano-fields).

The focused run passed 12 XML and 12 CSD comparisons per target. In `pnpm rust:verify`, native Rust, Node WASM and Chromium WASM each passed 341 XML, 216 CSD, 69 timing, 202 playback and Blue Live pairs, 30 runtime pairs, 114 resources and 14 host CSD cases. All 26 JS tests passed, including pending compilation and stale edits. Both original and canonical inputs load on 134/134 paths (77/77 distinct). Generation without external hosts remains at 46 paths and 27 distinct projects. No baseline or example changed. See [desktop verification](../desktop-workbench/evidence.md#phase-29-piano-roll-note-creation-and-removal).

## Phase 30 piano roll group edits

Starting at `35af1ca5d`, the [group handler](../../../rust/crates/blue-data/src/project/score/piano/editing/groups.rs) validates the entire batch against one placement and revision. Move and trim store only changed positions or spans. Removal sorts the requested indices once, partitions in authored order and merges the same notes and keys on undo. [Native regressions](../../../rust/crates/blue-data/tests/piano_roll/main.rs) check complete payloads, keys, stale edits, atomic failures, no-ops and replay. Direct and nested wire records reject positional input. The [consumer tests](../../../rust/js/index.test.mjs) check whether writes invalidate queued compilation.

The [differential fixture](../../../rust/parity/piano-roll27.mjs) compares the full ordered XML, projections and realtime and disk CSD against live TypeScript. Notes 0 and 2 in the original first roll move one beat and degree, trim one beat from the left, then disappear. Each prefix ends in a separate canonical reload. A second sequence exercises distinct deltas, an unsorted removal, fields and a template override. Independent review caught missing original-example reloads and a permissive standalone record decoder. Both now have regressions.

All 20 native piano tests passed. The placed PianoRoll filter passed 16 XML and 16 CSD cases on each target. Full `pnpm rust:verify` passed on native Rust, Node WASM and Chromium WASM with 345 XML, 220 CSD, 69 timing, 202 playback and Blue Live, 30 runtime and 114 standalone cases each. The separate host suite covered 14 CSD cases per target. Example load and generation coverage did not expand. See [desktop verification](../desktop-workbench/evidence.md#phase-30-piano-roll-group-edits).

## Phase 31 piano roll clipboard

The [native clipboard](../../../rust/crates/blue-data/src/project/score/piano/editing/clipboard.rs) captures selection order, authored values and overrides at copy time, independently of note keys. Paste computes time from the earliest start and pitch from the first selected note. It applies source-degree intervals to destination pitches, using twelve degrees for MIDI. The [native tests](../../../rust/crates/blue-data/tests/piano_roll/main.rs) cover reversed field order, mixed scales, precision collapse, zero-length legacy notes, XML escapes, exact replay and key allocation after a branch.

Electron’s snapshot reads fields in their stored order and the add-many handler writes them in definition order. For reversed historical XML we map each value to its own definition before copying so gain and route cannot swap. Across tunings we keep the first note on the requested pitch even if the degree counts differ. A shorter payload fills trailing target defaults. Extra or out-of-range values fail the whole edit. Saving and checked reopening still validate the complete document.

Independent review identified two additional failure modes. The JS wrapper now rejects nonfinite numbers before JSON can turn them into inherited templates. A checked lower bound on the destination roll's XML node count rejects an oversized paste before expanding defaults or allocating identities. The 700-note, 501-field regression checks the next identity against an unedited control. The estimate is only a lower bound and does not reserve space for the rest of the project.

The [live differential](../../../rust/parity/piano-roll27.mjs) adds an original chord at beat 5 and a mixed-start phrase with fields and an override. It checks canonical XML, ordered projections, realtime and disk CSD and reload. Native checks also compare the generated clipboard operation and replay. All 27 focused native tests and 28 JS tests passed. The placed PianoRoll filter passed 18 XML and 18 CSD comparisons per target. Full `pnpm rust:verify` passed on native Rust, Node WASM and Chromium WASM with 347 XML, 222 CSD, 69 timing, 202 playback and Blue Live, 30 runtime and 114 standalone cases per target, plus 14 separate host CSD checks. All 134 paths (77 distinct projects) loaded and reloaded. Portable CSD without external hosts remains 46 paths (27 distinct projects). See [desktop evidence](../desktop-workbench/evidence.md#phase-31-piano-roll-clipboard).

## Phase 32 piano roll properties

At `d77102f0b`, a placed PianoRoll could be edited by note but the authored settings were not exposed as a document edit. The [properties operation](../../../rust/crates/blue-data/src/project/score/piano/editing/properties.rs) exchanges the instrument, template, scale base, pitch method and transposition in place. The inverse retains those five values. The operation does not replace notes, note keys, field values, scale ratios or sibling placements. The projection reports the scale name and the exact method alongside the MIDI flag.

The [document tests](../../../rust/crates/blue-data/tests/piano_roll/main.rs) verify one-step history, redo after unchanged or invalid input, exact state restoration, XML and reload, and disallow unknown wire fields. An explicit note template equal to a newly chosen roll template would reload as inherited. Reject the edit to keep the override distinguishable. Frequencies must be finite and positive. Pitch methods range from 0 to 2 and transposition must fit a signed 32-bit integer. A valid extreme transposition can still overflow a rendered frequency, which produces a compile diagnostic. [Named instrument substitution](../csd-generation/evidence.md#phase-32-named-piano-roll-instruments) has separate regression coverage.

The [live TypeScript comparison](../../../rust/parity/piano-roll27.mjs) adds eight cases with ordered projections, a custom scale, named instrument, explicit overrides, Frequency, PCH, MIDI, and combined invalid, stale and unchanged edits. Compare complete XML, realtime and disk CSD before and after canonical reload. The [JavaScript document tests](../../../rust/js/index.test.mjs) cover strict payloads and cancellation of a pending compile only after a successful change.

All 36 native piano roll tests and 29 JavaScript binding tests passed. The placed PianoRoll filter passed 26 XML and CSD comparisons on native Rust, Node WASM and Chromium WASM. Full `pnpm rust:verify` passed 355 XML and 230 CSD cases per target, 69 timing cases, 202 playback and Blue Live pairs, 30 runtime pairs, 114 standalone resources and 14 host CSD comparisons. All 134 bundled paths (77 distinct projects) loaded before and after canonical reload on each target. Portable generation without hosts is unchanged at 27 of 77 distinct projects (46 paths). The [desktop evidence](../desktop-workbench/evidence.md#phase-32-piano-roll-properties) covers publication and editing.

## Phase 33 piano roll scales

`importScale` accepts bounded UTF-8 Scala text. The desktop owns the path. `resetScale` restores 12TET and 261.625565 Hz. Both swap just the placed roll's scale through history. Unison is implicit and the final interval is the repeating period. Keep authored coordinates, keys, templates, fields and MIDI behavior. Validate the count (1–4096), safe positive ratios, finite cents results and XML characters before publishing.

Follow the live `packages/blue-data/src/utilities/scala-scale.ts` interpretation. Electron's temporary renderer parser drops unison and assumes a period of two. This changes pitches for custom scales. `score/piano/tuning.rs` shares compensated period calculations between import and generation. Independent review reproduced different saved ratios at 1100 cents and different CSD at six repeats of 4/3 across native Rust and WASM. Both now match live TypeScript in the new cases. Reimporting the TypeScript save leaves the revision unchanged. JavaScript exponentiation can still differ by one rounding unit on other inputs such as 889 cents. The tests compare exact values.

- The 44 native piano roll tests include malformed and oversized data, no-ops, undo/redo, replay, subnormal boundaries, non-octave pitches and reload. Independent sample checks compared 35,005 octave powers across native and WASM against a high-precision reference.
- Six scale cases in `rust/parity/piano-roll27.mjs` compare live TypeScript XML and realtime and disk CSD before and after reopening. The focused run with setup projects passed 9 XML and 9 CSD cases per target. Full verification covered 361 XML and 236 CSD cases on each of native Rust, Node WASM and Chromium WASM. All 134 example paths (77 distinct projects) round-tripped. The pinned host-free generation set is unchanged at 27 distinct projects.
- Original implementation with the existing Blue model notice, [Scala format](https://www.huygens-fokker.org/scala/scl_format.html) and [exponential series](https://dlmf.nist.gov/4.2.E19). No added dependency, asset or license. Both locked inventories checked.

## Phase 34 piano roll field definitions

The ordered `fieldDefinitions` projection and `addField`, `updateField`, `moveField` and `removeField` operations use the canonical model in `score/piano/editing/fields.rs`. Each changed operation uses one history entry. New fields initialize existing notes. Changing a default affects future notes. Undo restores removed values and their original XML slots. A move reorders conventionally ordered fields and preserves historical custom value ordering. Replaying the inverse remembers which rows originally used each order.

- Tested mixed note orders, keys, save and reopen, commit, undo, redo, no-op and rejection without changing the pending compile. Unlike the Electron positional fallback on rename, the document edits a value by the definition it belongs to. A detached phrase pasted into its original roll follows reordered names or rejects an ambiguous schema change. Explicit paste payloads and cross-roll pastes still use destination positions.
- Review found object-shaped types and BOM-only names accepted as valid input. The wire now accepts only named string types and uses the same blank-name test as TypeScript. Literal, instrument-introduced and nested references are protected, including a nested substitution after a quoted literal less-than sign. Ambiguous nested dependencies conservatively block renames, moves and removals. Type and range changes cannot silently clamp or round authored values.
- 50 native piano roll tests and 31 JS consumer tests passed. Three live TypeScript cases in `rust/parity/piano-roll-fields34.mjs` exercise defaults, mixed order, referenced moves, type changes, reload and rejection. With setup projects, 6 XML and 6 CSD cases passed on each host. Full native, Node WASM and Chromium WASM comparison passed 364 XML and 239 CSD cases each, including realtime and disk profiles. The corpus retained 134/134 paths and 77/77 distinct originals with 27/77 generating without hosts.
- Original implementation with existing Blue notices. Both locked Cargo inventories passed. No new dependencies, assets, foreign code or XML constructs.

## Phase 35 piano roll note values

- The placed roll exposes each note's override and values in field definition order alongside its geometry. A typed template edit restores inheritance on an empty or shared template. A typed value batch validates the field, distinct note indices, bounds, finiteness and integer values for discrete fields before any swap. Reversible slots retain the original order in XML even when it differs from definition order.
- `rust/crates/blue-data/tests/piano_roll/main.rs` covers identity, validation, unchanged edits, history and save/reopen. `rust/parity/piano-roll-note-values35.mjs` compares mixed legacy field order, inherited and overridden templates, group values and rejected edits with live TypeScript. A follow-up for an empty legacy template passed all six focused XML and six CSD checks per target, including setup. The comparison treats empty template text as inherited. It does not normalize generated score text.
- `pnpm rust:verify` passed 54 piano roll tests and 367 XML and 242 CSD comparisons each on native Rust, Node WASM and Chromium WASM. The full example check still loads 134 paths (77 distinct originals). Host-free generation remains 46 paths (27 originals). Both locked inventories matched (34 portable, 871 desktop). Original changes under the existing license terms. No added dependencies, assets or notices.

## Phase 36 piano roll timing

- Typed snap and ruler operations validate enum strings and the complete named payload before swapping any values. The roll keeps its authored formats while following the project. The projection also resolves the primary and optional secondary format so native and JS editors agree when a project hides a locally enabled row. Disabling snap retains the step. Neither operation changes the project settings, note geometry, realtime CSD or disk CSD.
- `rust/crates/blue-data/tests/piano_roll/main.rs` covers all step and format names, legacy timing XML, invalid values, stale targets, replay, dirty state, placement keys, reload and siblings. `rust/parity/piano-roll-timing36.mjs` compares step changes, following the global ruler and restoring the local ruler against live TypeScript. The generated Node consumer checks cancellation on changed edits and continued compilation on unchanged and rejected operations.
- `pnpm rust:verify` passed 58 piano roll tests, 33 Node consumer tests and 370 XML and 245 CSD comparisons each for native Rust, Node WASM and Chromium WASM. All 134 paths (77 originals) loaded. Host-free CSD generation stayed at 46 paths (27 originals). Both Cargo inventories matched (34 portable, 871 desktop). No new assets, dependency changes or external code.

## Piano roll text preservation

- The Phase 36 follow-up distinguishes changing an existing field's settings from creating or renaming a field. Existing nonblank names containing tabs, line breaks or a historical reserved name can stay in place. Blank or XML-invalid names, duplicates, broken references and lossy numeric edits still fail. Independent review caught the blank-name exception. Rust's pre-existing reader can load an all-whitespace field name that TypeScript rejects. A changed definition cannot republish such a name. No reader or migration changes here.
- `rust/crates/blue-data/tests/piano_roll/main.rs` verifies the original name, field associations, value order, stable keys, dirty state and replay. `rust/parity/piano-roll27.mjs` compares loaded names, a trailing change in a tab-delimited note override and a shared template edit with live TypeScript. The Node consumer verifies cancellation on changed edits and no cancellation on rejected or unchanged requests.
- `pnpm rust:verify` passed 60 piano roll tests, 34 generated binding and consumer tests, and 373 XML and 248 CSD comparisons per target on native Rust, Node and Chromium WASM. All 134 paths (77 distinct originals) still load. Realtime and disk CSD generation without hosts still covers 46 paths (27 originals). No new dependencies, third-party code or assets. Portable and desktop inventories matched.

## Phase 41 arrangement operations

- The editing contract follows `packages/blue-app/src/shared/project-editor/patch-document.ts`, `packages/blue-data/src/arrangement.ts` and the numeric insertion rule from `packages/blue-app/src/shared/unified-library.ts` at `598dafeb1`. The TypeScript package is the live oracle. The model adds no XML fields. Add and Renumber sort the assignment and its existing opaque key together. Native history retains prior order even for unsorted imports. Paste uses a validated GenericInstrument snapshot including its opcodes and requires an available numeric slot. A copied assignment receives a new key.
- Editing supports a GenericInstrument body, comments, global orchestra and global score in one revision with title and score text. Old body-only wire patches retain their inverse shape. JS exposes detached targets, clipboard and authorable commands. Opaque structural history stays native. Script and BSB text is outside this Generic editor.
- New IDs must fit the supported numeric or ASCII named Csound grammar. Numeric aliases, conflicting helper names, invalid or ambiguous mixer links and unsafe Track or automation changes are rejected before publication. Unique source links follow a renumber while custom channel names remain in place. Renumber and Remove leave Piano Roll, tracker and authored score references unchanged, as in Electron. Check those references before playback. The supported ASCII ordering is deterministic and does not attempt locale-dependent collation of arbitrary imported labels.
- Adversarial review reproduced normalized mixer sentinels, empty legacy IDs, competing gate identities, enabling duplicate or invalid IDs, collisions with always-on and Blue Live helpers and JavaScript non-finite numbers becoming null. Fixed and independently rechecked. Regression checks cover these cases, independent pasted code, atomic text rejection, generated XML and CSD, savepoints, revision and key lifetime, undo branches and preserving a pending compilation on rejection. No physical UI or audible playback claim in this phase.
- The focused Orchestra run matched live TypeScript for 53 XML and 44 CSD cases on each of native Rust, Node WASM and Chromium WASM. Full `pnpm rust:verify` passed including 35 JS tests and the per-project generation manifest. All 134 paths (77 distinct projects) loaded before and after canonical reload. Host-free generation stayed at 46 paths (27 distinct projects). Passed 439 desktop tests, three ignored by default, the separate offline repeat/stop test, locked build and both Clippy modes, formatting, `pnpm test`, `pnpm lint` and whitespace checks. The 34 portable and 871 desktop Cargo license declarations matched. Original GPL-3.0-or-later changes using existing dependencies and notices.

## Phase 45 control edits

- `edit-bsb-performances` adds a detached per-assignment interface, typed performance writes and preset recall to the arrangement operation. The same document, revision and history boundaries apply on native Rust, WASM and the JS wrapper. The disposable builder is separate from the playing or saved project. Only a fully validated edit swaps into the assignment. The XML, replacement keys and automation identities remain owned by the portable model.
- [Control study](../../../rust/fixtures/bsb-controls.blue) and [integration tests](../../../rust/crates/blue-data/tests/bsb_performance.rs) cover nested gain and fixed parameter, continuous and stepped sliders, banks, XY, choices, text and file, line points, modified flag, grouped presets, revisions, rejection after a valid first member, undo and redo, canonical reopen and generation. Gain changes `gk_blue_auto0 init 0.25` to `0.5`. Snapshot2 of `blueLiveMidi.blue` sets cutoff to 1000 in TypeScript and Rust. [WASM edits](../../../rust/js/bsb.test.mjs) include stale revisions, malformed input, independent snapshots and invalidation of a pending compile only on publication.
- Independent review reproduced a divergent fixed value, duplicate mixer destinations and erasure of the last point in a manual line. Explicit writes now reconcile the named fixed parameter even when the authored value is unchanged. Ambiguous destinations are excluded on read and write. Manual lines keep a pinned origin. The detached preset menu also bounds expanded path storage. Tests exercise each reproduced failure. Unchanged automated members keep their automation, manual editing of a locked line is disabled even where Electron permits existing-point drags.
- Preset settings for removed widgets remain stored and are skipped. A malformed, ambiguous, automated or out-of-range matched change rejects the entire recall. A read-only review sample attempted 371 successive recalls across 63 interfaces. Nine rejected in `Aurora.blue`, including a stored baseQ of 2000 with a maximum of 100. These presets are preserved for correction. No live channel or sound-device claim.
- `pnpm rust:verify` passed, including 390 XML cases, 257 CSD cases, 210 playback and Blue Live pairs and 30 runtime pairs on native, Node WASM and Chromium WASM, 36 JS tests, all 134 example paths reopened and the 46 generation successes retained. Desktop compatibility before UI work passed 465 tests with four ignored. `pnpm test`, `pnpm lint`, formatting and whitespace passed. Original work using the existing Rust and Electron scopes and bundled notices, with no dependency or asset changes.

## Phase 46 instrument drafts

- `edit-blue-synth-builder-instruments` exposes the editable body, globals and comment plus a builder-only `alwaysOn` string. Omitting the field preserves the existing text. The semantic history labels, pending draft checks and [Orchestra lifecycle tests](../../../apps/blue-gpui/src/workbench/orchestra_test/bsb.rs) cover switching, discard, combined publication, undo and redo through a save. Existing opcodes, parameters, presets, controls and stable keys survive text edits. The older GenericInstrument wire omits the new field. Script instruments remain protected.
- Independent review reproduced an always-on name collision introduced by the expansion of a control, including through preset recall. Check the prepared expanded helper before publication. A legacy public patch must also admit its inverse, so it cannot clear an already conflicting helper if the reverse edit would be refused. The native history can replay an opaque repair. [Rust](../../../rust/crates/blue-data/tests/bsb_performance.rs) and [WASM](../../../rust/js/bsb.test.mjs) cover helper rejection, retained siblings and regenerated code after reopening.
- `pnpm rust:verify` passed on native Rust, Node and Chromium WASM including 390 XML cases, 257 CSD cases, 210 playback and Blue Live pairs, 30 runtime pairs and 126 standalone resources. All 134 example paths reopen. The host-free CSD manifest stays at 46 successful paths. No XML format or project dependency change.

## Phase 48 BSB interface authoring

- `author-bsb-widget-designs` adds reversible creation of all 15 Electron widget families, sibling positions, stored resize with optional origin, rename, removal, scalar properties, automation permission and grid settings. The interface projection is detached. Structural and geometry edits use the existing arrangement inverse and invalidate stale generation. This phase leaves UI state and collection editors to later work.
- `bsb_structure`, `bsb_properties` and `bsb_performance` passed 24 tests covering nested ownership, preset keys, exact canonical reopen, conflicting aliases, recorded points, history, rejection and CSD. Review found disabled automation data at risk, orphan IDs capturable on rename, chained substitutions, built-in instrument placeholders, blank legacy IDs and checkbox resolution. Added guards and regression coverage. Existing parameters retain their values and identities.
- `pnpm rust:verify` passed including 391 XML and 258 CSD cases per native Rust, Node and Chromium WASM target, 126 standalone cases and 14 host CSD comparisons. The live TypeScript differential authors nested changes on Control study. Its initial TypeScript save assigns missing mixer parameter IDs once before sharing the input across implementations. No XML comparison masks were added. `pnpm test`, `pnpm lint` and whitespace checks passed. Original code in the existing scope, with no added dependencies, assets or notices.

## Phase 50 BSB selection operations

- Group and break preserve the identity and relative order of selected siblings. Electron positions a new group at the minimum origin and insets children by ten. Break adds the stored origin. The model rejects order changes that would switch the winner of a duplicate replacement key or change a chained substitution.
- Copy takes a strict canonical widget forest with independently rekeyed copies on paste. Internal references are adjusted while original automation and preset data stay attached to their owners. Review caught unresolved destination tokens, missing mixer routes and repeated score walks. Paste checks the destination and reserves existing automation IDs in one walk. Seven selection tests cover save and reopen, inverses and identity, CSD, malformed data and atomic rejection.
- `pnpm rust:verify` passed including Node WASM copy, break, paste and canonical reopen, 391 XML and 258 CSD comparisons each in native Rust, Node and Chromium and 14 host CSD comparisons per target. `pnpm test`, `pnpm lint` and whitespace checks passed. Original implementation using existing XML readers and writers with no new dependency or notice.

## Phase 51 BSB presets

- `manage-bsb-instrument-presets` adds an ordered tree including empty and same-name folders, typed preset operations and standalone XML transfer. Paths count both folders and values within a revision. Moves retain IDs. Imported trees receive new IDs and internal selection references. The JS and WASM bindings expose the same tree, operations and read-only export.
- [Ten native tests](../../../rust/crates/blue-data/tests/bsb_preset_authoring.rs) cover the supported values, history state identities, replay, reloaded XML and CSD, nested moves, invalid imports and rejected operations with redo intact. Independent review reproduced six failures. Capture now checks parameter ambiguity, line bounds, XY ranges and an invalid legacy empty dropdown. Synchronize rejects stray wire fields. The projection budget is checked before a move, rename or import can publish an unreadable tree. Rechecked all six against Node WASM.
- [The live TypeScript comparison](../../../rust/parity/arrangement41.mjs) captures the Control study interface, recalls Loud, updates it, synchronizes the tree and recalls the capture. It compares XML and realtime and disk CSD at every step and after reload. The fixture supplies the same new preset ID in place of a generated UUID. Reviewed the existing Java preset and widget contracts at `3ca3f405`. The XML format is unchanged. Rust retains full control precision where Electron formats some values to ten fractional digits. Adding a name preserves the relative order of existing siblings after manual moves. Electron resorts the entire same-kind list. Legacy instruments lacking a preset tree can create their first entry.
- `pnpm rust:verify` passed 392 XML, 259 CSD, 126 standalone and 14 host CSD comparisons on each of native Rust, Node WASM and Chromium WASM. The per-project generation manifest is unchanged at 27 of 77 distinct originals and 46 of 134 example paths without hosts. `pnpm test`, `pnpm lint` and whitespace checks passed. Original implementation within existing license scopes. No new dependency or asset.

## Phase 52 Mixer entry identity

- The two Gain instances in `rust/fixtures/mixer-insert-study.blue` have distinct controls and bindings. `mixer_inserts.rs` exercises interleaved sends and effects, branch-after-undo, revision and foreign keys, linked parameters, XML restoration and activation. Desktop history tests verify the savepoint, generation invalidation on real edits and preservation on a no-op.
- `rust/parity/mixer52.mjs` compares the 14-step edit sequence with live TypeScript. The existing render paths and XML writers are unchanged. Native Rust, Node WASM and Chromium WASM ran 393 XML, 260 CSD, 210 playback and Blue Live pairs, 30 runtime pairs and 14 host comparisons each. Standalone generation remains 27 of 77 distinct originals across 46 of 134 paths.
- Adversarial review led to explicit protection for nested Blue Live automation, the reserved BlueMixer name, strict tap strings and invalid send activation. Restoring previously loaded content through history is independent of public activation checks. Moves stay within one channel. Routing authoring, live gates and library copies remain separate.
- Ran `pnpm rust:verify`, `pnpm test`, `pnpm lint`, locked desktop tests, build, Clippy for both configurations and offline engine checks. Original Rust and JavaScript within existing license scopes. No dependency or format change.

## Phase 54 Project effects

- `ProjectDocument::effect_snapshot`, `copy_effect_widgets` and `MixerEdit::EditEffect` share the ordered mixer identities and BSB validators. Publish one inverse for the entire definition and control batch. Local opcodes, sibling instances, bypass, control IDs and authored comments survive. Effects do not store instrument presets.
- Adversarial tests caught ID reuse on successive pastes, missing final checks for stored parameter aliases and restored placeholders, a positional nested property shape, and a no-op discrepancy when old font sizes round during serialization. `effect_editing.rs` and `rust/js/effect.test.mjs` cover these paths. Effect code now expands widget and parameter values before applying local opcode aliases, matching TypeScript even when two effects define equivalent opcodes under different names.
- `rust/parity/mixer52.mjs` compares canonical reloads and both CSD modes with the live TypeScript model. Native Rust, Node WASM and Chromium WASM passed 395 XML and 262 CSD cases, 210 playback and Blue Live pairs, 30 runtime pairs and 14 host comparisons each. Generation without hosts remains 27 of 77 distinct originals across 46 of 134 paths.
- The offline blue-engine test edits Pre from 0.25 to 0.5 while Post stays at 0.75, saves and reopens the insert study. At 440 Hz the 16-bit PCM peaks changed from 984 to 1967. This verifies an explicit rerender. No audio device, live parameter write or library original was used.
- Ran `pnpm rust:verify`, `pnpm test`, `pnpm lint`, locked GPUI tests and build, both Clippy configurations and four offline engine tests. No new dependencies, formats, licenses or assets.

## Phase 57 channel identity and linked gates

[The document index](../../../rust/crates/blue-data/src/project/editing/identity.rs) now keys each strip and its two ordered insert lists by document-local identity. [Mixer operations](../../../rust/crates/blue-data/src/project/mixer/editing.rs) preserve Event flags, disabled gates and legacy Master solo, restore two different original captions on undo and retain fractional render beats. A group edit requires one exact persisted ID on each side. A supplied gate flag must be boolean. Public gate edits during bypass fail atomically, including through WASM. This is stricter than Electron's low-level patch and follows its disabled controls.

[Native commands](../../../rust/crates/blue-data/tests/mixer_inserts.rs), [layer tests](../../../rust/crates/blue-data/tests/layers.rs) and [JS operations](../../../rust/js/mixer.test.mjs) cover stale and foreign targets, malformed companions, blank and reserved names and redo preservation. The [differential exercise](../../../rust/parity/mixer52.mjs) compares typed gate metadata and XML through edit, undo, redo and reload. The adversarial reviews found stale Score headers, competing draft loss, invalid bypass writes, nullable flags, name validation and inconsistent route resolution. The fixes include a real Audio header click, history branching and save-conflict coverage. Existing Rust and GPUI license scopes and notices remain unchanged. No dependency, asset or migration was added.

`pnpm rust:verify` passed 69 timing, 401 XML, 268 CSD and 126 resource cases per target on native Rust, Node WASM and Chromium WASM, plus 210 playback and Blue Live pairs, 30 runtime pairs, 41 wrapper tests and 14 host CSD comparisons. The desktop run passed 567 regular tests, five opted-in offline engine tests, locked builds and Clippy with and without zoom-probe. Also checked `pnpm test`, `pnpm lint`, format, OpenSpec and whitespace.

## Phase 58 mixer levels

[SetChannelLevel](../../../rust/crates/blue-data/src/project/mixer/editing.rs) validates document, revision, strip and manual ownership before publication. The inclusive range is −96 to +12 dB. A zero change has no inverse. A real change uses the existing Volume parameter and one history entry. The private inverse restores the exact prior value, even for out-of-range legacy data. Neither bypass nor a minimum fader alters automation or mute.

Compared with the MIT @blue/data behavior on the [insert study](../../../rust/fixtures/mixer-insert-study.blue) and a linked automated track. [Native tests](../../../rust/crates/blue-data/tests/mixer_inserts.rs), [wrapper tests](../../../rust/js/mixer.test.mjs), [typed examples](../../../rust/js/types.test.ts) and [differential exercises](../../../rust/parity/mixer52.mjs) cover sources, Subchannels and Master, exact fixed values and parameter metadata, malformed requests, undo, redo, save, reopen, XML and both CSD targets. No migration, third-party material or dependency change.

`pnpm rust:verify` passed 69 timing, 402 XML, 269 CSD and 126 resource cases per target across native Rust, Node WASM and Chromium WASM, 210 playback and Blue Live pairs, 30 runtime pairs, 42 JS tests and 14 host comparisons. All 134 paths and 77 originals still load. The host-free generation manifest remains 46 paths and 27 originals.

The [offline check](../../../apps/blue-gpui/src/workbench/mixer_test/audio.rs) compares the two PCM peaks independently on an isolated source. Unity must measure 982–984 counts. At −12 dB the target ratio is 0.25119 with one 16-bit count allowed at each peak (about 0.00128 in the ratio). Both channels measured 984 at unity and 247 at −12 dB, a ratio of 0.25102. The study spans one second, including the half beat after the tone. Reopening produces identical XML, disk CSD and sampled results. A separate mute check requires silence. Playback changes on replay, with no live gain writes.

## Phase 59 panning operations

[Typed mixer edits](../../../rust/crates/blue-data/src/project/mixer/editing.rs) support enablement, four law values, boost, strip mode and an individual position, width, left or right fraction. Editing one fraction leaves inactive values, automation and parameter IDs in place. Mono eligibility is computed separately from stored mode. Automated controls, stale addresses, unknown modes, invalid laws, nonfinite numbers and values outside [0, 1] cannot publish. No XML migration was needed.

The [native suite](../../../rust/crates/blue-data/tests/mixer_inserts.rs), [JS API tests](../../../rust/js/mixer.test.mjs), [declaration examples](../../../rust/js/types.test.ts) and [live differential exercise](../../../rust/parity/mixer52.mjs) cover all five operations. A 23-step comparison checks projections, XML and both CSD targets, including disable, restore and crossed sides. The [desktop tests](../../../apps/blue-gpui/src/workbench/mixer_test/pan.rs) verify independent undo steps and replay, cancellation, save, branch preservation and active playback invalidation through the same project history path as gain.

`pnpm rust:verify` passed 69 timing, 404 XML, 271 CSD and 126 resource cases per target on native Rust, Node WASM and Chromium WASM. Also passed 211 playback and Blue Live pairs, 30 runtime pairs, 44 wrapper tests and 32 host comparisons. The 134 paths and 77 originals still open. Host-free generation remains 46 paths and 27 distinct projects.

## Phase 60 independent project effects

Compared [TypeScript Effect](../../../packages/blue-data/src/mixer/effect.ts) and the [Electron patch](../../../packages/blue-app/src/shared/project-editor/patch-mixer-bluelive.ts) with [Rust transfers](../../../rust/crates/blue-data/src/project/mixer/effect_transfer.rs) and [mixer edits](../../../rust/crates/blue-data/src/project/mixer/editing.rs). Creation uses a separate preview document. Each insertion allocates a new entry and independent controls. Private history can detach a copy with a retained curve. Public removal still protects referenced automation.

[Native tests](../../../rust/crates/blue-data/tests/effect_transfer.rs) cover grouped-track depth, stable dropdown targets, UDOs, orphan and curve guards and replay. Independent review found a 0.25-point font rounded to zero on save. The old WASM build accepted that payload and the project could not reopen. Both clipboard and ordinary XML now undergo typed validation. A 12.25-point transfer retains its precision before project save. Repeated duplication after reload reserves live widget, slider, item and parameter IDs. [Batch checks](../../../rust/crates/blue-data/tests/effect_editing.rs) reject references to a knob created then renamed or removed in the same draft.

[JS checks](../../../rust/js/effect.test.mjs) cover invalid anchors, middle insertion, stale transfers, in-flight compilation and literal numeric controls without parameters. [Comparisons](../../../rust/parity/mixer52.mjs) check full XML with stable aliases for fresh IDs across each sequence. Replacing, swapping or duplicating IDs failed by injection. Realtime and disk CSD and [offline PCM](../../../rust/parity/audio.mjs) agree across independent edits.

`pnpm rust:verify` passed on native, Node WASM and Chromium WASM with 69 timing, 405 XML, 272 CSD, 126 resource cases, 211 playback and Blue Live pairs, 30 runtime pairs and 32 host comparisons per target. Also passed 45 wrapper tests. All 134 paths and 77 originals loaded. Host-free generation remained at 46 paths and 27 originals.

## Phase 61 mixer routing

Compared [live routing](../../../packages/blue-data/src/mixer/live-routing-plan.ts), [compiled aliases](../../../packages/blue-data/src/mixer/mixer.ts) and [Electron validation](../../../packages/blue-app/src/shared/mixer-routing-validation.ts) with the [graph](../../../rust/crates/blue-data/src/project/mixer/routing.rs) and [typed commands](../../../rust/crates/blue-data/src/project/mixer/routing_editing.rs). A proposed output must be eligible against every edge including disabled and zero sends. An unrelated existing fault may remain during repair. Rename tracks each inbound edge. Removal redirects each edge separately to Master and stores the removed chain and keys for undo. The XML schema is unchanged.

Adversarial review reproduced a BOM versus NEL alias disagreement, a blank legacy destination and a Master orphan that acquired a solo route. [Routing tests](../../../rust/crates/blue-data/tests/mixer_routing.rs) now cover all three. [Ordering regressions](../../../rust/crates/blue-data/tests/mixer_ordering.rs) cover an enabled send with a bypassed Subchannel path. The generator preserves the usual order when emitted dependencies run forward. On damaged legacy graphs only, it can ignore bypassed edges for ordering when otherwise a harmless edit makes an audible send run backwards. Active feedback is still an error. This intentional recovery extends Electron's behavior.

[Writer checks](../../../rust/crates/blue-data/tests/mixer_writers.rs) cover literal calls, masked strings and comments, later BSB parameter offsets, Machine templates, global code, effects and pending helper substitutions. Opaque scripts block destructive changes without execution. Default names skip orphan writers. [Effect transfers](../../../rust/crates/blue-data/tests/effect_transfer.rs) pin known writer destinations by key, including bypassed effects and opcodes. Replacing a removed Subchannel by name cannot revive a transfer. Unclassifiable writers are refused.

[Native and WASM comparisons](../../../rust/parity/mixer52.mjs) exercised edits through undo, redo and reload with full XML, control identities, realtime and disk CSD and playback gates. [Offline renders](../../../rust/parity/audio.mjs) compared PCM against live TypeScript. `pnpm rust:verify` passed on native Rust, Node WASM and Chromium WASM with 69 timing, 406 XML, 273 CSD, 126 standalone resource cases, 211 playback and Blue Live pairs, 30 runtime pairs and 32 host comparisons per target. All 47 wrapper tests passed. All 134 paths and 77 originals loaded. Host-free generation remained at 46 paths and 27 originals.

## Phase 62 mixer sends

[Typed send editing](../../../rust/crates/blue-data/src/project/mixer/send_editing.rs) shares the [routing graph](../../../rust/crates/blue-data/src/project/mixer/routing.rs) with strip outputs. An accepted move preserves the original assignment, entry, parameter and gate identity while rebinding the owner and tap. The project clipboard follows a destination through rename and refuses a same-name replacement. Master cannot originate a send. The XML schema is unchanged.

[Send tests](../../../rust/crates/blue-data/tests/mixer_sends.rs) exercise the full-precision authored amount, ownership and atomic rejection. With an authored level of 0.27, a fixed fallback of 0.51 and a curve starting at 0.83, Duplicate and Paste create independent manual parameters at 0.27 and retain the curve. The original is unchanged. Adversarial cases exposed a malformed imported amount replacing good clipboard content and an ambiguous compiled alias masking a feedback path. Now copy and relocation require a valid amount, and the graph accounts for potentially matching routes during repair. Projected sends reuse their strip's choices. A fixture with 250 sends and 100 Subchannels avoids 25,250 duplicate choice records.

[Mixed chains](../../../rust/parity/mixer52.mjs) compare live TypeScript with native Rust, Node and Chromium WASM for XML, CSD, parameters, replay and gates. [Engine checks](../../../rust/parity/audio.mjs) match PCM for Pre and Post placement and reload, with an attenuated source and soloed Subchannel. Zero and diverted sends are silent. `pnpm rust:verify` passed on each target with 69 timing, 407 XML, 274 CSD, 126 resource, 211 playback and Blue Live pairs, 30 runtime pairs and 32 host comparisons. All 48 JS tests passed. The example counts remain 134 paths and 77 originals loaded, 46 paths and 27 originals generated without a host.

## Phase 65 mixer meter preferences

[Typed operations](../../../rust/crates/blue-data/src/project/mixer/editing.rs) edit enablement and the selected profile independently. The snapshot exposes both fields and validated realtime output count. The same channel parser serves CSD generation. [The desktop starter](../../../apps/blue-gpui/samples/Untitled.blue) selects metering and the mixing scale as in [Electron’s data model](../../../packages/blue-data/src/mixer/mixer.ts). Its direct-output sine still bypasses the Mixer. Older XML with omitted meter settings keeps the disabled and linear defaults. Adversarial review identified a load discrepancy with line-wrapped keys. XML now trims profile tokens with ECMAScript whitespace as in [readEnum](../../../packages/blue-data/src/utilities/xml.ts). Operation inputs still require the exact key.

[Native tests](../../../rust/crates/blue-data/tests/mixer_meters.rs), [typed JS examples](../../../rust/js/types.test.ts), [wrapper tests](../../../rust/js/mixer.test.mjs) and [the differential study](../../../rust/parity/mixer52.mjs) check all five keys, whitespace, unsupported values, closed shapes, private inverses, stale requests, no-ops, failed replacement, replay and branch identity, independent settings across save and reload and unchanged unmetered generation. [Workbench checks](../../../apps/blue-gpui/src/workbench/mixer_test/meters.rs) cover history labels, dirty state, channel identities, concurrent publication, a pending render tail, playback cancellation and a current-profile no-op. Neither meter operation rebuilds the Score projection on commit, undo or redo in [the work-count test](../../../apps/blue-gpui/src/workbench/timeline/tests/redraw.rs).

`pnpm rust:verify` passed on macOS arm64. Each of native Rust, Node WASM and Chromium WASM passed 414 XML cases, 281 CSD cases, 211 playback and Blue Live pairs, 30 runtime pairs, five opt-in meter cases, 126 standalone resources and 32 host comparisons. All 54 wrapper tests passed. All 134 paths and 77 distinct originals loaded both directly and after canonical reload. Host-free generation remains 46 paths and 27 distinct originals. The per-project manifest and TypeScript oracle are unchanged. See [desktop meter evidence](../desktop-workbench/evidence.md#phase-65-mixer-meters) for actual playback and UI checks.

## Phase 69 automation point and range edits

Compared the six typed edits with the [Electron range functions](../../../packages/blue-app/src/shared/automation-range-math.ts), [authoring rules](../../../packages/blue-app/src/renderer/components/workbench/panels/score/automation/automation-line-utils.ts) and live TypeScript XML and CSD at `99c9171c0`. Java Blue `3ca3f405` provided secondary first-point and boundary behavior. Native, Node and Chromium each passed 436 XML and 298 CSD cases, 216 playback pairs and 32 host cases. All 56 JS tests passed.

The [point tests](../../../rust/crates/blue-data/tests/automation_points.rs) cover equal-time order, protected legacy coordinates, enabled and disabled lines, invalid targets, atomic rejection and exact save/reload. Authoring rounds the nonnegative quotient as Electron does, then reconstructs the decimal step. Review caught 0.15 on a 0.3 grid, an inner anchor lost when stitching a disjoint move and a changed quantized value outside the move. A new origin can shift binary rounding across a playback step. Reject such uncertain nonconstant quantized splits. Recheck all sides after stitching. The intentional destination tie order preserves the prior exterior tail where the Electron helper would reverse it.

Ran the [explicit replay test](../../../rust/crates/blue-host/tests/playback/realtime_automation.rs) with Blue Engine, double Csound 7.1, 44.1 kHz stereo, null output and disk PCM. Changing the beat-four Master point from −18 to −12 dB gave −8.997 dB at three seconds, undo gave −11.992 and redo −8.997. Disk values were −8.999, −11.997 and −8.999. All five windows per pass met the 0.12 dB tolerance. This is server adapter evidence. Ordinary desktop Play still uses the previous path until Phase 71. Original GPL-3.0-or-later work, existing in-tree fixtures and behavior references only, no dependency or distribution change.

## Phase 70 mixed placement and automation

`pnpm rust:verify` passed across native Rust, Node WASM and Chromium WASM with 437 project XML comparisons, 299 CSD comparisons, 216 playback and Blue Live pairs, 32 host comparisons and 58 JS tests. The interleaved Track fixture derives from the existing local mixer fixture. Generated audio stays in temporary storage. This change uses original code under the existing GPL-3.0-or-later scope and adds no dependencies or distributed media.

The keyed projection keeps object slots independent of interleaved clips. Tests exercise insert, duplicate, paste, delete, undo, redo, branching, repeated names in nested groups, retired keys, unequal timebases, step ordering, partial overlap, unrepresentable anchors and incompatible original, sync and repitch durations. Joint moves clamp all members by the same delta. Review corrections include preserving rounded beat endpoints when deriving BBF duration, strict scale edge decoding and the floating-point boundary at zero. The checked operation rejects the whole candidate before publication if any member fails. Save, reload and generation cover both the portable operation and wire adapter.

The opt-in `replay_joint_range_repositions_attack_and_gain_together` test used the Phase 66.5 native engine with Csound 7.1 and null output. A one-beat shift moved the attack and gain envelope together. Undo restored the original onset and redo restored the shift. At the corresponding times the measured left-channel gains followed −6, −9, −12, −15 and −18 dB within 0.01 dB on both the explicit replay and disk paths. No live update or physical output is claimed.

## Phase 72 live control history

Typed inverse metadata admits supported manual changes and Mixer or linked Audio gate edits in both directions after publication. A mixed or structural change, Event gate, obsolete startup, invalid owner or unverified control timing cannot inherit an active run. Positive compiler checks admit generated controls, direct scalar effect gains and direct oscillator amplitude paths. They exclude unproved arbitrary DSP. Enabled automation stays protected even below two points. The desktop and portable tests cover cancel without history, one release, savepoint, undo and redo, same-name and bypass checks, linked Audio preserving Event flags, meter hold through history and invalidation on topology change. See [delivery, real sound and visual limits](../desktop-workbench/evidence.md#phase-72-live-project-controls).

## Phase 73 automation delivery

Automation-only history, including Multi Line edits without placement changes, advances the active document fence. Geometry previews and presentation-only changes do not send audio commands. The portable tests exercise frozen clocks, bypassed and init-rate effects, both manual locks, out-of-window points, fixed seeds and exact undo. Independent review caught a loop ending on a color edit, an obsolete startup seed check after a manual change, partial release of a deferred group and missing installed definitions. All have focused regression checks.

The Electron comparison exposed rejection of fractional selections on continuous linear lanes whose split slopes differed by rounding. Compare both endpoints on each finite outside interval with an error bound of 16 machine epsilons times the largest absolute endpoint. A linear difference reaches its extremum at an endpoint. Preserve the strict tests for quantized, step, exponential and infinite intervals. The two-row study tests both viewport ranges and verifies outside samples after XML reload to 1e-12 dB and exact undo. See [desktop and PCM evidence](../desktop-workbench/evidence.md#phase-73-live-automation).

## Phase 74 scheduled Score

The desktop classifier admits a committed single note move only when the current player owns a scheduled run. A temporary drag sends nothing. The worker checks the document, contiguous revision and unchanged startup against each preceding authored snapshot. The host separately checks the last sounding candidate. The FIFO holds up to eight waiting edits. Loss of authority or overflow requires replay.

With the scheduled PianoRoll fixture the same note moved from beat 9 to 11, undo restored 9 and redo restored 11. Save and canonical reload retained beat 11. Desktop tests checked a missed onset, Stop, explicit replay of the saved project and invalidation by a duration change. Portable tests crossed simultaneous attacks while preserving stable occurrence keys and order. A delayed rejection for a superseded request cannot hide a newer pending undo. An indeterminate result still retires the run even if another edit is waiting.

## Phase 75 project UDO text

Use [project-udos.blue](../../../rust/fixtures/project-udos.blue) for two AdjustLevel overloads in authored order. Native Rust and WASM now expose project opcode keys, style-specific inputs, outputs, code and comments. Replace text through a revision-bound operation labelled Edit Project UDO. This first operation changes existing project definitions only. Embedded lists, names, ordering and signatures stay intact. The panel follows separately.

The live TypeScript comparison in `rust/parity/project-opcodes.mjs` edits each overload, clears comments, repeats a no-op and compares state, canonical XML, realtime and disk CSD at every step and after reload. Four native tests cover malformed fields, missing or foreign keys, embedded isolation, empty clears, XML text, redo and opaque inverse replay. The desktop session test covers savepoint travel, an external save conflict on a new branch and explicit playback invalidation. Only committed changes abort pending JS compilation.

Independent review found that a Modern declaration without outputs must display an empty field. The comparison adds a third definition to check this while keeping canonical void syntax. Validation now checks raw JS fields before JSON can silently stringify a Date or convert a nested object with toJSON. Both reviewer regressions passed on the rebuilt bindings.

`pnpm rust:verify` passed with 443 XML, 300 CSD and 32 host comparisons per target on native Rust, Node and Chromium WASM. All 60 JS tests passed. The portable example manifest is unchanged at 27 of 77 distinct originals generating without hosts. All 134 paths loaded and round-tripped. `pnpm rust:ui:verify` passed with 727 ordinary tests. Workspace tests, lint, formatting and affected post-review reruns passed. No new dependencies, assets or notice obligations. The original study is documented in [fixture provenance](../../../rust/fixtures/README.md). No UI or new audio claim in this change.

## Phase 77 project UDO definitions

The [project UDO study](../../../rust/fixtures/project-udos.blue) exercises a Classic and a Modern AdjustLevel. Native Rust, Node WASM and Chromium WASM run the same creation, duplicate, signature, text, movement and removal steps against the live [TypeScript data model](../../../packages/blue-data/src/opcodes/opcode-definition.ts). The JS wrapper rejects malformed records and leaves a pending compilation alone on no-op and rejection. Runtime keys survive replay. The copy receives an independent name and key. Shape and order are also compared after XML reload.

Independent review prompted comparisons of trimmed names and quoted Classic types, detection of comment delimiters outside quoted defaults and protection of omitted arguments. Regressions verify preservation of the original spelling, XML, revision and redo. Declaration guards conservatively reject active references, dependency-breaking moves and unresolved dynamic lookups. The [Csound declaration reference](https://csound.com/manual/opcodes/opcode/) and Csound’s command-line optional-argument and array cases inform type handling. This is a check of supported declarations. It cannot establish that arbitrary Csound or dynamic code compiles or infer which overload a caller needs.

The eight native definition tests and `pnpm rust:verify` passed, with 444 XML, 301 realtime and disk generation, 216 playback and Blue Live, 30 runtime, five meter, 126 standalone resource and 32 host CSD comparisons per target. All 62 JS tests passed. Workspace tests, lint and whitespace checks passed. No new dependencies, assets or notices.

## Phase 78 UDO conversion and preview

At 0564f3962 compare both styles, preview source, conversion, rejected edits and replay with packages/blue-data/src/opcodes/udo-utilities.ts. The JS preview takes five declaration fields. Empty Classic output is displayed as 0 in Blue where Electron leaves it empty. This normalization is for display only. Conversion handles simple declarations. Unsupported defaults, ambiguous or missing xin, unsafe assignments and mismatched returns stay intact. Adversarial review added guards for multiline strings, loop counters, labels, Classic K and multiple xout. Targeted Csound 7.1 syntax checks supplement the fixtures. The checks do not prove arbitrary expressions, call side effects or compilation.

pnpm rust:verify passed 445 XML, 302 CSD, 216 playback and Blue Live, 30 runtime, five meter and 32 host comparisons per native, Node and Chromium WASM target. All 134 paths round-trip, 27 of 77 distinct originals generate without a host. The 16 parity tests and 64 JS tests passed. pnpm test and pnpm lint passed. Original implementation within existing licensing, no dependency or notice change.

## Phase 79 Instrument opcode editing

Compared typed arrangement opcode operations and declarations with the live @blue/data oracle at 88b0f9f0d. The instrument-udos.blue study binds three different ToneGain definitions to project, Generic and BSB owners. Seeded missing default Mixer UUIDs once through TypeScript before host comparison. Native replay and JS tests cover stable keys, a copied Generic instrument, wrong owners, stale revisions, rejected batches, retained BSB controls, save/reload and alias output. No change to XML or compiler semantics. The BSB clipboard remains separate work.

Independent review reproduced name capture on Add and Duplicate, removal of an externally consumed name by body deduplication, alias chaining, takeover by another assignment or overload and JS discriminator coercion. Added focused rejection and replay tests. New ambiguous changes can be rejected conservatively. Historical local overloads still use the existing name-based compiler rules. This guard examines authored assignments and discoverable callers, without executing scripts. Phase 80 separately covers the downstream merge into Mixer effects.

pnpm rust:verify passed native Rust, Node and Chromium WASM comparisons including 446 XML, 303 CSD, 216 playback and Blue Live, 30 runtime, five meter, 126 standalone and 32 host cases each. The harness passed 16 tests and JS passed 66. pnpm test and pnpm lint passed. Original GPL work with an original fixture and no new dependencies or notices.

## Phase 80 Effect opcode editing

Mixer effect definition operations now edit an ordered local UDO list. A temporary handle resolves a new opcode within the same command. Stable entry and opcode IDs identify existing rows. Consult `rust/crates/blue-data/tests/effect_udos.rs`, `rust/js/effect-opcode.test.mjs` and `rust/parity/mixer52.mjs`. Checks cover wrong owners, same-name effects, caller and definition changes in either order, rejected captures, undo, redo, reload and generated source. Independent review surfaced redirects through earlier equivalent instrument bodies and downstream effects. Added guards and tests including enabled tracks and staged aliases. These checks cover statically identified callers, without inferring every dynamically generated voice.

`pnpm rust:verify` passed with 447 XML and 304 CSD cases, 216 playback and Blue Live pairs, 30 runtime pairs, five optional meter cases and 126 standalone resources per native, Node WASM and Chromium WASM run. The live TypeScript reference passed 69 cases. The JS boundary also rejects changing property reads and incorrect targets. No schema or dependency change.

## Phase 81 UDO exchange and completion

The new `OpcodeDefinition` value owns its name, style, inputs, outputs, comments and body. Standalone Blue XML is the lossless transfer form. Csound source omits Blue metadata. Compared to `packages/blue-data/src/opcodes/udo-utilities.ts`, the parser retains meaningful comments in bodies, rejects incomplete batches, restricts CSD input to the orchestra and refuses unsupported strings and comments that cross declaration boundaries. A typed insertion creates fresh keys, including per-row effect aliases within one draft. Pasting may choose a safe copy name. Import keeps supplied names or reports a conflict.

See `rust/crates/blue-data/tests/udo_exchange.rs`, `rust/parity/project-opcodes.mjs` and `rust/js/opcode-transfer.test.mjs`. Checked native replay, XML and CSD, Classic and Modern overloads, stale and malformed operations, invalid fields, same-name owners and rejection without publication. Adversarial review found that deduplication could leave a caller without its prior exported name. Added candidate comparison for project imports, including unrewritten Modern defaults, plus declaration-boundary, exact identifier and incomplete-input regressions. A parallel build linked a new regression against the previous library. Rebuilding passed all nine exchange tests.

`pnpm rust:verify` passed with 479 XML, 305 CSD, 216 playback and Blue Live pairs, 30 runtime pairs, five optional meter cases, 216 standalone resources and 32 host comparisons on each of native, Node WASM and Chromium WASM. This integrated run included the separate Zak and Frozen XML work. All 73 JS tests passed.

## Phase 81.5 Score authoring

At e5aa3293d plus the score authoring change, `pnpm rust:verify` passed native Rust, Node WASM and Chromium WASM against the live TypeScript sources. Each passed 485 XML and 305 CSD cases, 216 playback and Blue Live pairs, 30 runtime pairs, five meter cases, 216 standalone resources and 32 host comparisons. All 74 JS wrapper tests passed. See [the structural comparison](../../../rust/parity/structure20.mjs), [layout cases](../../../rust/crates/blue-data/tests/score_layout.rs) and [placement cases](../../../rust/crates/blue-data/tests/structure.rs). The authored cases compare canonical XML, keyed content, both generation modes and reopen at successive edits. Native replay also checks exact keys.

An absent arrangement loads empty. An absent score seeds a SoundObject group and layer, while an explicit empty score stays empty. The migration still checks the historical root PolyObject before defaulting. Reference loaders were Electron Blue Data at 08715afa8 and Java Blue 3ca3f405. New content uses existing formats. Tests exercise group and row order, nested children, Pattern sources, linked mixer names, clip order, stale and rejected operations, redo and detached identity restoration.

Independent review reproduced a protected automation reference disappearing when a layer contained a frozen original. Removal now checks stored descendants without making them editable. Review also demonstrated that enabling a mixer after creating an unlinked Audio mode Track could make muted events sound. New unlinked Tracks require Event mode even when the mixer is bypassed. Adding provisioned strips in Audio mode remains open. The parity reference edits the data model and does not prove mixer provisioning in the Electron UI.

## Phase 85 Library transfers

The definition ID survives replacement and history. Imported IDs remain reserved after deletion. Independent placement consumes the copied XML. A linked placement must still resolve the captured definition. The same-project choice can offer just a link when the content has project references. Reference checks include nested groups, other definitions, clips, live and frozen content. Remove the wrapper before deleting a referenced definition. Validation includes the enclosing PolyObject depth and a second read of the canonical encoding. Detached XML preserves fractional font sizes that would produce unreadable project XML.

Seven native project-library regressions cover linked propagation and independent copies, save and reopen, deletion guards, exact nested key and link restoration, collisions, depth and encoding. Instrument and effect tests check fresh identities, preset recall by dropdown ID, local bypass versus enabled library insertion and invalid routing. The JS document contract exercises linked and independent inserts, edits, stale and rejected patches, reload and comparison of both generated CSDs against live TypeScript on Node WASM.

`pnpm rust:verify` passed. Native, Node WASM and Chromium WASM each passed 498 project XML, 309 CSD and 255 resource comparisons, plus 32 host CSD comparisons. All 134 example paths and 77 distinct originals load before and after canonical reload. The unchanged host-free generation manifest covers 27 distinct successes. The new interactive document scenario runs on native and Node, with the shared corpus on all three targets.

## Phase 87 BlueSynthBuilder creation and conversion

- Added `addBsb` and `convertGenericToBsb` through arrangement history. The default interface is an editable empty Group with a 10 × 10 DOT grid and snapping. A conversion swaps the builder state and discriminator on the existing assignment, retaining the key, authored body, comment, globals, mixer routing, local UDO keys and both enable flags. Unlike the Electron constructor and the Java ArrangementEditPanel converter at 3ca3f405, conversion retains an explicitly disabled instrument. No XML format changes.
- Native tests cover numeric reservations, both gates, exact replay and reload, local opcodes, unchanged routed disk and realtime output, and invalid targets preserving redo. The live TypeScript comparison in `rust/parity/arrangement41.mjs` follows Electron’s `snapshot-mixer-orchestra.ts` and exercises edits through both original assignment handles after conversion. Review added the actual JS wrapper round trip and invalid calls alongside the strict type checks.
- `pnpm rust:verify` passed native Rust, Node and Chromium WASM with 499 project XML, 310 CSD, 255 standalone and 32 host CSD cases per target. All 77 originals across 134 paths loaded and reloaded. The unchanged host-free generation manifest accepts 27 originals. All 75 JS consumer tests passed against the release WASM build. No dependencies or new material from outside the existing license scopes.

## Phase 88 Instrument replacement and transfers

- Reversible replacement swaps a supported instrument with its default GenericInstrument and keeps the assignment key, public ID, gate and valid linked routes. Undo restores the original builder and opcode keys. Exact defaults are no-ops. `importInstrument` uses the next free numeric ID and inserts after the chosen assignment, even when ordinary clipboard Paste has no gap. GenericInstrument and BlueSynthBuilder files reuse the standalone XML loader and rekey copied widgets, parameters and local UDOs. Java at 3ca3f405 uses the same .binstr envelope. Follow Electron’s default Generic replacement and insertion order. No new XML representation or dependencies.
- Adversarial review reproduced an insertion before an exporting instrument which could change an existing caller’s ToneGain implementation. Import and Paste compare the surviving opcode bindings in compilation order before allocating identities. Existing external users also protect definitions on removal and replacement. Tests cover an accepted insertion after the exporter, rejected insertion before it, built-in shadowing, invalid inputs, stale documents, unchanged CSD and preserved redo. These checks cover identifiable references. Dynamic Csound code is not fully analyzable.
- Passed 37 focused native tests and `pnpm rust:verify`. Native, Node and Chromium passed 500 project XML, 311 CSD, 255 standalone resource and 32 host CSD cases each. The live TypeScript arrangement comparison covers file insertion, replacement and reload. All 75 JS tests passed, including public WASM import, replacement, malformed XML and conflicting UDO rejection. The 134 paths and 77 distinct originals load and reopen. Host-free CSD generation remains 27 of 77.

## Phase 89 BlueX7 instrument editing

- Compared the Electron BlueX7 and SysEx implementation at `09d6598da` with native Rust, Node WASM and Chromium WASM. The live TypeScript study in `rust/parity/blue-x7.mjs` checks assignment snapshots, edits and no-ops, operator and pitch envelope points, post-processing, rejected slots, bank then single import, exact XML, both CSD modes and canonical reopen. The comparison caught and corrected a one-step packed detune discrepancy. The historical bank velocity mask can yield 8–14. Reject those values to keep imported voices inside the loader’s 0–7 domain.
- `blue_x7_authoring.rs` exercises all 151 controls, mixed legacy values, separate instances, automation and identities, stale commands, undo, redo and standalone exchange. Single dumps enable all outputs, banks preserve the existing switches. Both replace post code. The name, comment, parameter IDs and automation stay with their owner.
- `pnpm rust:verify` passed on all three targets with 501 project XML, 312 CSD, 255 resources and 32 host CSD cases each. The corpus remains 77/77 unique projects and 134/134 paths accepted and 27/77 distinct originals generating without hosts. JS consumers and strict declarations cover both creation and editing.
- Rendered the study’s Node WASM disk CSD with the local arm64 Blue Engine using `--run-csound -- -W -s -o`. Stereo 44.1 kHz PCM16 absolute peaks were 11,753 initially, 8,877 after changing algorithm and envelope and 2,327 for the reloaded single import (313,227 frames). This checks offline output with the existing bundled orchestra. Live replacement and physical MIDI hardware were outside this check.

## Phase 90 Script instrument editing

- Compared `PythonInstrument` and `JavaScriptInstrument` at `b71d9974a` with their Electron starter text, assignment names, local UDOs, independent globals, comments and rename history. Native Rust and both WASM environments exercise create, text edit, rejection without a runtime, XML reload, identity and snapshot comparisons. Reference code never evaluates the authoring fixtures. Native exchange tests include copied UDO ownership, named inserts and refusal of destructive edits when a nonempty script can hide references.
- Independent review found Python aliases being applied to source before evaluation. The regression in `script_instrument_authoring.rs` now sends original source, applies the project/local ToneGain collision mapping to generated Python Csound and verifies both output profiles. The JavaScript host retains Electron’s unaliased result. Script authors should avoid ambiguous JavaScript UDO names. The same tests cover host failure with unchanged history and XML.
- The real CLI refused both Electron-authored test projects with no grant. With the matching `--javascript` or `--java-jar` grant each generated disk CSD with the expected 220 Hz oscillator and global initialization. No device playback was attempted. The real Jython integration test used two fresh helpers and a syntax error. No dependencies or licenses changed. Starter source is from the existing MIT TypeScript models.
- `pnpm rust:verify` passed on native Rust, Node and Chromium WASM, including 503 project XML, 314 CSD, 255 resource cases and 32 host comparisons per target. The example inventory remained 77/77 distinct, 134/134 paths loading, 27/77 distinct originals generating without hosts. The workspace test and lint rerun passed, including the previously intermittent Clojure test.

## Phase 91 Project code panes

- At `16755443e`, compared independent Tables, Global Orchestra and Global Score edits with Electron’s TypeScript project, including reserved function numbers, Unicode, XML-sensitive text, save, canonical reload and both generated CSD profiles. Native tests cover the generated table advancing from 3 to 4, undo/redo, instrument independence, stale patches, dirty state and failed edits.
- Adversarial review identified that Serde also accepted an object wrapping a unit variant. Reproduced against the first WASM build. The corrected raw and typed APIs reject malformed selectors without advancing the revision. The fresh Node regression passes.
- `pnpm rust:verify` passed 504 XML, 315 CSD and 255 standalone cases per target (native Rust, Node WASM and Chromium WASM). No parser, file format, dependency or notice changes. Original Rust and adapter code in existing scopes.

## Phase 91 Project Properties

- Compared project properties with Electron at `3adb0aa19`. Checked changed headers with separate realtime and disk rates and block sizes, author, Unicode and tabbed notes, media paths and canonical reload on native Rust and both WASM targets. The typed settings edit accepts a subset of authored fields and preserves unrelated legacy values. Tests cover coupled block/channel limits, malformed batches, stale requests, Clojure ordering and absent versus explicit empty plugin sections. No project load or edit starts dependency resolution.
- `pnpm rust:verify` passed 505 project XML, 316 CSD and 255 resource cases per target and 78 JS consumer tests. Scoped lint and whitespace passed. The form edits project data only. Refreshing FRAME placements after a sample rate change, including historical decimal spellings, belongs to the following [timing phase](../../roadmap.md#score-media-and-live-playback). No external code, dependency, license or notice changes.

## Phase 91.5 Tempo and meter editing

The score timing commands validate and replace tempo and meter maps through document history. Native, raw and managed WASM and TypeScript comparison cases cover validation, replay and saved geometry. Review found four defects. We now guard sub-millibeat graph gaps without silently rewriting older data, require string curve tags at both adapter boundaries, recode a three-beat duration and repeat into one 3/4 bar, and refresh frame placements on effective sample-rate changes.

After save and reload a six-beat test with a 60 to 120 BPM linear ramp over four beats and 7/8 at bar two produced audio at 0.484490, 1.750113, 3.000113 and 4.000113 seconds for beats 0.5, 2, 4 and 6. Blue Engine disk render at 44.1 kHz measured within 0.12 ms of 0.484375, 1.75, 3 and 4 seconds. No physical device test. `pnpm rust:verify` passed including 507 XML, 318 CSD, 255 standalone and 32 host cases per target. Scoped Vite+ lint, formatting and whitespace passed. Original work in existing scopes with no new assets, dependencies or notices.

## Phase 96 Clip grid authoring

Use the scene and cell contracts in `specs/125-clips-scene-authoring` and the Electron project editor's `patch-clips.ts`. `clips_editing.rs` covers commit, replay, duplication with fresh IDs, movement, occupant checks, stale edits, branch preservation and reload. Track and group removal capture sparse cells in the removal history entry. A deletion after reload must not release an authored ID to the allocator. Independent review caught that case, mismatched JavaScript and Rust whitespace, fieldless changes and positional slot input. Regression checks include a non-ASCII name and missing or replaced occupants.

`pnpm rust:verify` passed. Native Rust, Node WASM and Chromium WASM each compared 515 project XML and 319 CSD cases, 255 standalone resources and 34 host CSD cases. The live TypeScript grid sequence compares XML and both Score CSDs after changing launch settings, editing a bin, moving scenes, setting and clearing Stop and removing a scene. Managed bindings also cover creation, independent copies and stale patches after reopening. No new dependencies, assets or notices.

## Phase 97 Clip transfers

At `839972629` the Electron reference was `prepareClipPlacement`, the Track item and library actions and `ScenePlacementDialog.tsx`. Copy a root Track item to a bin on its own Track, paste a document-local snapshot across Tracks, move or copy cells, or import a detached SoundObject. A linked Instance retains its project definition. Finite placement rechecks destination occupancy and the revision at submit. It appends through the mixed Track ordering model and removes precisely those keys on undo. There is no SQLite mutation.

Independent review led to tests for both rounding directions of whole loops, Global Score tempo for Original audio, invalid prefixes, unresolved tuning, linked definitions and combined XML and preview size limits. Thirteen native transfer tests and `pnpm rust:verify` passed. Native Rust, Node WASM and Chromium WASM matched the TypeScript reference on 517 XML, 321 CSD and 255 resource cases plus 34 host comparisons each. The differential suite exercises explicit fractional placement and rejected overlaps. Original code under existing component terms with no dependencies or third-party resources added.

## Phase 103.5 Managed MIDI input

The Rust document owns key and velocity mapping, Scala tuning and the two literal constants. Native tests, the JS binding checks and live TypeScript comparisons passed in `pnpm rust:verify`. Each of native Rust, Node WASM and Chromium WASM passed 520 XML cases, 323 CSD cases and 255 standalone resource cases. All 77 originals at 134 paths still load after canonical reload. The focused selection included ten XML and seven CSD cases. The desktop tests cover entering, cancelling, saving, undoing and redoing constant changes and rejecting delayed scale results.

## Phase 104 Blue Live workspace

Native model tests cover reversible grid and saved-set edits, stable IDs, detached copying, blank historical cells, note ordering, ties, relative fields and rejection of mixed unsupported batches. Each target in `pnpm rust:verify` compares the Live authoring and trigger fixture against the TypeScript implementation. The ordinary Score CSD stays independent of Live cell edits. XML and project content survive reload. Undo history remains in memory.

## Phase 135 JMask parameters

The typed JMask payload accepts all six generator families, eight ordered distribution slots, modifier settings and point arrays. Seed travels as signed decimal text. Omitted optional modifiers indicate defaults. Explicit null, positional structs, unknown members and incompatible modifiers fail. The native tests and 91 Node WASM tests exercise edits, generated text, undo, redo, stale and bad requests and no-op cases. An independent review exposed publication past the XML depth ceiling. A nested Probability edit now fails before history publication, retains the prior document and revision, and leaves the previous redo valid. Whole-project XML validation on changed generator edits follows Tracker’s existing rollback approach.

## Phase 137 Machine editing

Machine edits use the placement key, revision and document through the SoundObject command. The BSB builder swaps as a unit after validating design references, private bindings, preset paths, reserved names and XML limits. Interface Edit Mode and Edit Code have separate inverses. The typed API retains inactive buffers. At coincident points only the effective last point changes. A review regression with a slider step of 0.1 and an envelope resolution of 0.25 stores the slider at 0.8 and the envelope at 0.75 before and after XML reload.

The Machine UDO list owns distinct runtime keys per placement. Native tests in `machine_opcodes.rs` exercise duplicate names with the project and sibling Machines, scoped references, generated aliases, lock state, stale targets, add, reorder, removal, undo, redo and reload. Machine definitions that merge into a differently named definition must not strand a caller in another scope. The adapter tests exercise both control and UDO operations via Node WASM with strict TypeScript usage in `rust/js/types.test.ts`. No new dependencies or distribution changes.

## Phase 138 Note processors

Save As submits a preset-only operation against the captured document, revision and scope. The active chain stays unchanged. The open draft adopts only its own resulting revision. Import appends copies. Overwrite, cancellation, stale edits and replay are covered in the native and GPUI suites. Review found that differently spelled seeds could clear redo even with identical XML. The model now compares prepared values, with commit, undo, equivalent chain and preset writes and redo covered in `note_processor_editing.rs`. Node WASM exercises all five new families including the signed seed minimum, overflow refusal and disabled seed preservation.

## Phase 139 Score selection and transfer

Compared `packages/blue-app/src/shared/project-editor/patch-score.ts`, `ScoreTimeCanvas.tsx` and `main/unified-library/project-adapter.ts` at 93bbd2bc3. GenericScore measures raw note ends, including tied notes and quoted fields. PolyObject uses the unbounded host-free generation path. Instances use the direct shared definition's subjective duration. Other families retain their durations. A missing runtime or invalid measurement blocks the whole selection. No script permissions or external command execution were added.

`selection_objective.rs`, `selection.rs` and `machine_conversions.rs` exercise cross-family moves and grouping, exact authored units, frame and second durations, unchanged selected members, nested keys, XML, replay and stale or foreign references. Conversion retains the placement key and appends the converted Machine within its layer. Python On Load and External syntax have no equivalent in Machine. Undo restores them. BSB paste copies private UDOs and presets, rekeys controls and gives each parameter a fixed line. The clipboard preserves fractional BSB font sizes.

Rust uses captured row offsets for grouped paste and retains the destination slot on replacement, including Track clip interleaving. Electron resolves the rows in the active view and issues separate remove and add operations. Rust keeps timing and commits one replacement with new keys. Review caught unsafe bulk expansion. Replacement checks the 32 MiB detached XML budget used for Clips and the parser node count before fan-out. The resulting project must pass the XML size and depth checks before publication. Cut and removal remain guarded for protected structures. Linked entries are tied to the originating document.

`rust/js/score-transfers.test.mjs` covers checked operations through the Node WASM wrapper, including a detached instrument from `copyLibraryInstrument`, rejected edits and canonical reload with generated CSD. The full portable run passed on native Rust, Node and Chromium, including all 77 distinct originals across 134 paths. No new dependencies, external assets or helpers.

## Phase 140 Orchestra and UDO authoring

The Electron [assignment patch](../../../packages/blue-app/src/shared/project-editor/patch-document.ts) appends Add even when invoked from a row. Its file import inserts after the clicked row and allocates from the global number space. Clipboard paste can be refused when there is no available ID in the requested interval. The [exchange suite](../../../rust/crates/blue-data/tests/instrument_exchange.rs) checks all five Add and import classes, stable keys and order after undo, redo and reload, Mixer and Track reservations and surviving callers. The desktop picker tests include a late reply with newer edits. Track-owned instrument creation, replacement and transfer need a separate destination and remain open.

The specialist checks cover Generic text and private UDOs, BlueSynthBuilder controls and presets, BlueX7 voice and bank import, and Python and JavaScript authored sources. See [instrument UDOs](../../../rust/crates/blue-data/tests/instrument_udos.rs), [same-name library transfers](../../../rust/crates/blue-data/tests/library_instruments_effects.rs), [BlueX7](../../../rust/crates/blue-data/tests/blue_x7_authoring.rs) and [script instruments](../../../rust/crates/blue-data/tests/script_instrument_authoring.rs). Two independent copies now exercise the same dropdown item and preset IDs with private UDO keys. Recall changes only the target through replay and canonical reload. Refused routing keeps redo. Script transfer grants no execution permission.

Group commands resolve distinct keys against the captured owner. Movement preserves relative order and validates crossings. Removal checks remaining callers against the final list. Both use typed inverses. A review case with two conflicting definitions from the same owner showed that a surviving literal call to uniqueUDO0 could change meaning. The guard now compares emitted definitions under generated names as well as their owners. A comment alone does not block a move. The [WASM adapter tests](../../../rust/js/project-opcode.test.mjs) cover revision, cancellation, malformed arrays and reload. [Machine tests](../../../rust/js/machine.test.mjs) include the nested command and competing local IDs. Library style changes require both sides of the signature and the body. The guarded converter handles detached drafts.

Full portable verification passed, including 655 XML, 438 CSD, 334 playback and Blue Live pairs and 267 standalone resources on native Rust, Node WASM and Chromium WASM. All 34 host comparisons and 94 Node checks passed. Hardware, live instrument hot replacement and keyboard-only bank traversal are separate checks.

## Phase 141 BSB geometry and performance

Review reproduced a risk when an editor sends both XY coordinates for a single-axis keystroke. An interpolated peer can write a new point into the untouched Machine envelope. A stored fixed value can also differ from the widget readout. The new SetX and SetY typed operations target exactly one binding, including live parameter resolution and Machine phase. SetXy remains paired. No schema change or new dependency.

[Machine replay](../../../rust/crates/blue-data/tests/machines10.rs) checks both directions at a phase between control points, preserves the other lane, and verifies canonical reload, undo and redo. The [WASM regression](../../../rust/js/bsb.test.mjs) checks independent edits, wrong fields, nonfinite input and reload. Full portable verification passed, including native, Node WASM and Chromium WASM comparisons for 655 XML, 438 CSD, 334 playback and Blue Live pairs, 267 standalone resources and 34 host cases.

## Phase 146 Batch Freeze and Unfreeze

The [Electron operation](../../../packages/blue-app/src/main/freeze-score-objects.ts) toggles each selected source or frozen wrapper, including mixtures. One typed operation now checks distinct placements, revision, history state, filenames and render eligibility before replacing any member. The inverse retains the exact original objects and stable slots. Thirteen native cases include same-name mixed selection, aliases, stale and divergent clones, reload without WAVs, invalid members, savepoint and redo. Full portable verification passed including native, Node and Chromium XML/CSD comparisons. After moving eligibility checks earlier, the native Freeze tests and all-target blue-data Clippy passed again. This is a native editing command with unchanged XML and WASM interfaces.

## Phase 167 BSB bank sizing

Electron exposes Num Sliders for both banks in [BSBPropertySheet.tsx](../../../packages/blue-app/src/renderer/components/workbench/panels/orchestra/bsb/BSBPropertySheet.tsx). The GPUI designer's existing field now changes the count with one typed edit. Surviving members retain their references and appended defaults are normalized to the bank range. The model preserves replacement keys and rejects a shrink that removes a reference from Csound, automation or a Score lane. Either direction is refused while presets are attached, pending a lossless remap policy. GPUI requires a whole number from 1 to 1024 and bounds generated identity size. Electron's input rounds and clamps.

The native cases cover both orientations, reference and limit rejection, history and reload, and CSD substitution from a new slider. A Node WASM consumer applies the typed edit and reopens the grown bank. The full portable suite also verified the existing Chromium corpus. The runtime count operation itself was exercised in Node. Existing child-derived group minima and padding are retained. This pass reviewed the Electron controls in source. Matched bank and nested-group captures across zoom, dropdown option editing, line and XY workflows and platform font qualification remain open.

All twelve native bank and designer structure tests and the typed Node WASM count operation passed. Review found unsafe shrinking across Csound references and unbounded identity allocation. Both are validated before publication.

## Audio-mode Track creation with linked mixer provisioning

`add-audio-track-creation` allows `StructureEdit::AddGroup { group_type: ScoreGroupType::Track, .. }` and `StructureEdit::AddLayer` on `Group::Tracks` when `trackLayerMuteSoloMode` is `audio` (with `mixer.enabled` either `true` or `false`), atomically provisioning the linked `channelList` (when absent) and default `channel` (empty authored name, `Master` output, default pan/fader values, empty pre/post chains, five globally unique parameter IDs) while keeping grouped Track channels strictly ahead of flat Orchestra channels. Trusted history-only `DetachGroup`/`DetachLayer` variants undo both Score and provisioned Mixer entries back to exact prior XML and preserve `GroupKey`, `LayerKey`, `MixerChannel` `NodeId`, and parameter `uniqueId`s across redo, while user-initiated `RemoveGroup`/`RemoveLayer` continue to reject linked Tracks with `EditError::LinkedScoreStructure`.

Independent adversarial review identified and verified fixes for: rejecting `UNLINKED_ASSOCIATION` (`"null"`) IDs/names when creating a missing `channelList`, rejecting `group_id` collisions with `list_associations` or `channel.association`, and allocating Score + Mixer keys in a single `IdentityIndex::allocate` closure (`allocate_score_branch_with_mixer_channel`) so exhausted allocation leaves `next` intact. Verified by 14/14 `score_layout` tests, `subtree_allocation_failure_leaves_the_counter_and_index_intact`, `clippy --workspace --all-targets --offline -- -D warnings`, and `pnpm rust:ui:verify` (1,277 passed, 0 failed, 61 ignored). Original Rust code under existing GPL-3.0-or-later scope; no new dependencies.

## Dropdown items, line definitions and library automation

`BsbEdit::DropdownItem` addresses items by identity and `BsbEdit::LineDefinition` addresses lines by index and expected name, so a stale row is refused. [entries.rs](../../../rust/crates/blue-data/src/project/bsb/widget/design/structure/entries.rs) proves that presets and enabled automation still select the same entries before it publishes a change. The selected dropdown item keeps its identity through a move, and a narrower line range clamps its points. Both are intended differences from Electron. A live TypeScript, native, Node WASM and Chromium WASM comparison covers the edited XML and CSD.

[Library tests](../../../rust/crates/blue-data/tests/library_instrument_automation.rs) carried enabled automation from a project to a library, into another project and back with the same curves and generated CSD. No loss was found and no transfer code changed. At that time GPUI had no command that inserts a library instrument into a Track. A [later change](#library-instruments-on-a-track) added it.

## Generated and scripted Blue Live cells

Live cells generate through the Score generator with Electron's time behavior, tempo scaling, target order and whole-batch failure. The `Blue Live` parity fixture compares PatternObject, PianoRoll, JMask, Tracker, PolyObject, Instance and processor cases with live TypeScript. Triggering changes no project state.

Python, JavaScript and Clojure cells run only under the existing launch options. Every runtime that the cells, nested objects, processors and On Load code need is checked before the first host call. One script session lasts for a powered run and runs On Load once. JavaScript `const`, `let` and `class` names last for one run of a cell. Electron evaluates them globally, where the second run of such a cell appears to fail, so this difference is intentional.

Unseeded random processors and JMask draws get a new seed for each batch, supplied by the host. Score and disk rendering still need authored seeds. Tests cover equal and different seeds, zero host calls without a grant, On Load counts, recovery after a faulty script and a real Java helper across batches.

Limits: 64 notes for each batch, 64 p-fields after p3 and 1,024 bytes of quoted text, as the engine client requires. External, Machine, audio, frozen, Lines and Zak cells and external Scala tunings are refused. One large native generator cannot be interrupted while it runs.

## Library instruments on a Track

`LayerEdit::SetInstrument` puts a detached copy of a library instrument on a Track in one history step. New parameter identities are allocated, and undo restores the exact earlier XML. Replacing an instrument leaves the automation assignments of the layer as they are, as in Electron. Review assigned Generic, BSB, BlueX7 and Python instruments repeatedly to two Tracks. Parameter identities stayed unique and every save reloaded identically. An audio clip is written to a bin only while the bin still holds the content that the drop saw.

## Mixer channels of instruments and Tracks

`keep-mixer-channels-with-instruments` gives each Orchestra instrument ID one linked source channel, in the same history step as the instrument. Adding, pasting and importing create a channel, renumbering and renaming carry it, and removing the last instrument with an ID removes it. Removing a linked Track or Track group removes its channels and its own instruments, and is refused only when something outside calls an opcode of such an instrument. Undo restores identities, effects, Sends and automation. The owning code is [linked.rs](../../../rust/crates/blue-data/src/project/mixer/linked.rs) and [channels.rs](../../../rust/crates/blue-data/src/project/instrument/editing/channels.rs), with [channel tests](../../../rust/crates/blue-data/tests/instrument_channels.rs) and live Electron comparisons in `rust/parity/arrangement41.mjs`.

Intended differences from Electron: a channel without an association is matched by its Java Blue name and not by position, and a channel that matches no instrument is kept and not dropped. Opening a project changes no channel.

A new project has Electron's fixed Mixer defaults: panning on, a pan law of -3 dB, no off-center boost and Track Mute and Solo in `audio` mode. Mixer Enabled follows Program Settings. The template holds the linked channel of its first Track.

## Track instrument edits

`add-track-instrument-menu` adds `NewInstrument` and `ClearInstrument` to the layer edits and lets every instrument edit address an Orchestra assignment or a Track. [Site resolution](../../../rust/crates/blue-data/src/project/instrument/editing/site.rs) is shared by the text, UDO, BlueSynthBuilder and BlueX7 edits. [Track tests](../../../rust/crates/blue-data/tests/track_instrument_editing.rs) cover exact undo and redo, identities, save and reload, and a Layers parity case compares create, clear and edit with live Electron.

Setting, clearing or removing an instrument is refused only if known code would call a UDO that no longer exists or whose remaining definition has other argument types. The message names the UDO and the caller. Script instruments no longer block an unrelated edit. Electron makes the edit without a check.

## Edits that make no sound

`keep-playing-through-every-edit` classifies every operation for a running pass. [silent.rs](../../../rust/crates/blue-data/src/project/operation/silent.rs) lists the edits that change no sound, such as names, colors, heights, markers and comments, with no wildcard, so a new edit has to be placed. Undo and redo use the class of the command, except where they bring back a clip or stop. All other edits are taken live or wait for the next Play. The desktop behavior is in the [workbench evidence](../desktop-workbench/evidence.md#playback-continues-through-every-edit).

## Phase 189 — Editing bundled BSB tuning

The native regression in `bsb_performance::bundled_patterns_bass_drum_tuning_survives_reopen_undo_and_redo_in_both_profiles` uses the existing Patterns Layer Group example. Edit the b909 bd_tune binding (parameter 2058652931) to 0.625. Reload reproduces the canonical XML. Realtime and disk CSD each change exactly one initializer. On the original document, undo restores the original XML and generated text and redo restores the edit, including identity and history state.

All 13 native bsb_performance tests passed with the locked portable toolchain. The independent review confirmed this narrow comparison. This test-only addition changes no runtime contract, permissions or dependencies. No script ran. It does not test history after reopening, editing through WASM, Electron interchange or acoustic equivalence.

## Phase 199a Layer structure and color

At 09f23ca18 plus this change, a layer insertion can address either a group or an ordinary nested PolyObject by key. Row moves and removals resolve the same owners. A removal plan validates the full departing set including linked Tracks, mixer strips, Clips, automation and opcode references. Keeping a newly empty group and deleting it are separate decisions. Structural history restores exact runtime identities. The validation candidate is temporary, and history retains the detached data. Menu preparation and validation can copy the document. Measure latency on large scores in Phase 215.

Independent review found a Track ordering bug when both a caller and the Track providing an opcode departed. The regression suite checks both orders, a surviving caller, an originally protected lane and restoration of links. A second review found that generated numeric Track IDs can also resolve mixer strips by name. Removal now refuses a changed fallback route on a surviving enabled voice, including across groups. This conservative check applies even to voices that might not use a matching route. The tests distinguish safe exact associations from newly acquired or lost fallbacks. Immediate item color changes store only differing slots and their prior colors. They exclude descendants and neighboring rows. Frozen and Instance items with unsupported color targets reject the entire edit. Frozen is more restrictive than Electron and is tracked for Phase 202. The live comparison now normalizes both the raw RGB layer and the opaque item before deciding whether a color changed.

The [portable context tests](../../../rust/crates/blue-data/tests/score_layout/context.rs), [Track dependency tests](../../../rust/crates/blue-data/tests/instrument_channels.rs), [desktop conflict test](../../../apps/blue-gpui/src/project/session.rs) and public wire probes check rejection, replay, empty owners, exact keys, redo preservation, branch-after-undo and file conflict. The desktop test observes the stop callback on structural edits and replay. It protects an externally changed file and reopens a separately saved copy. This is lifecycle evidence, with no physical audio claim.

`pnpm rust:verify` passed. Native, Node WASM and Chromium WASM each passed 743 project XML, 516 CSD and 270 resource comparisons plus 38 host CSD comparisons. Counts are suite totals. New cases in [structure20](../../../rust/parity/structure20.mjs) and [layers21](../../../rust/parity/layers21.mjs) exercise nested changes and immediate colors against TypeScript, including equal RGB with different stored alpha. No project XML schema, runtime service or dependency changes.

## Phase 199b Reversible layer heights

SetHeights and ResetHeights resolve unique row keys in the same container
and require the anchor in the batch. SetDefaultHeight targets a group or
nested PolyObject. A bad final row or preset rejects the full operation.
Private inverses preserve both height index and optional custom value,
including historical representations. Tests cover mixed presets, custom
limits, future rows, explicit reset, unchanged and rejected operations,
exact XML restoration, stable targets and redo.

The public adapter and TypeScript checks cover private payload rejection,
invalid shapes and live reference height changes. Portable verification
passed with 744 XML and 517 generation cases per native, Node WASM and
Chromium WASM target. The [desktop checks](../desktop-workbench/evidence.md#phase-199b-layer-heights)
also exercise history, stored-only playback reconciliation and save conflict.

## Phase 201a Pattern cells and timing

The group target and every row key must still resolve together. The public
Layer edits validate cells and step length before publishing one inverse.
The last write to a repeated cell wins. Empty rows keep 16 zero bits.
Loading without a length gives four beats. Rust retains its positive signed
32-bit limit, which rejects values above 2,147,483,647 that TypeScript
can accept. Live comparisons record this boundary separately.

New writes allow indices 0–1,048,575, at most 65,536 submitted writes and
16 MiB of affected row storage. These are domain checks after decoding.
Existing longer rows retain their active cells. A regression reproduced
a retained one-MiB buffer after undoing a distant step. Large contractions
now release excess capacity. JS consumers should use the active indices
for identity. Very long legacy rows may have an exclusive end beyond the
exact integer range of a JavaScript number.

Native, Node WASM and Chromium WASM passed 751 project XML, 519 generation,
363 playback/Blue Live pairs, 270 standalone and 38 host generation
comparisons per target. All 77 distinct originals across 134 paths opened
and reopened. Coverage includes strict fields, rejected final updates,
oversize indices, duplicate targets, no-op redo preservation, generated
timing and restoration. See [desktop gesture and session coverage](../desktop-workbench/evidence.md#phase-201a-pattern-layer-group-painting).

## Phase 202a Pattern row sources

Pattern source operations check the direct row and source together.
The placed grid API still rejects embedded targets. The native tests
exercise same-name siblings, trigger preservation through replay, wrong
row, kind and revision, XML and generated notes. The live TypeScript
comparison includes inner steps and row text. Independent review added
negative type checks in both directions, including assignment through a
placed helper. Strict consumer type checks passed again after tightening
the two patch types.

On macOS, pnpm rust:verify passed native Rust, Node and Chromium WASM
with 752 XML and 520 CSD cases each, 270 standalone resources and 38
host CSD comparisons each. All 77 unique originals across 134 paths
loaded before and after canonical reload. Generated notes do not prove
audible playback. Original code in the existing license scopes.

## Phase 202b Frozen wrapper color

Only the direct Frozen item's background bypasses the general object
properties check during layer color preflight. The existing sparse inverse
retains private source data and IDs. Native tests cover undo, redo,
reopen and Unfreeze with differing original and wrapper colors. The
muted layer fixture compares matching and differing wrappers with live
TypeScript. A final incompatible Instance still rejects the whole edit in
Rust and WASM, deliberately stricter than the reference.

On macOS pnpm rust:verify passed 754 XML and 522 CSD cases on each of
native Rust, Node WASM and Chromium WASM. All 77 originals across 134
paths loaded and reopened. See the [offline render](../desktop-workbench/evidence.md#phase-202b-frozen-wrapper-color)
for the separate WAV check. Original edits in existing license scopes.

## Phase 240 Bounded undo

The [history owner](../../../apps/blue-gpui/src/history/retention.rs) charges both stacks against 200 actions and 64 MiB of estimated retained data. Compared [Electron’s policy](../../../packages/blue-app/src/main/project-history.ts) and historical [103 FR-013](../../../specs/103-global-undo-redo/spec.md). A native counting allocator measured 320,992 bytes for 1,000 short text edits, 266,376 for 200 1-KiB edits and 15,733,648 for 16 1-MiB edits. Dropping 1,000 nested effect inverses released 60,055,534 bytes against an estimate of 60,071,534. The study and patterns runs also overestimated by 16 bytes per action. These results support a separate byte ceiling for large swaps. See the change design for the measurement method.

The private build-time derive accounts for retained allocations, capacities and shared values. It uses the existing locked proc-macro2, quote and syn dependencies. License inventories now include the local GPL crate. Each step reserves the larger direction and selection metadata. Temporary candidate and rehearsal documents, allocator overhead, the live project and recovery files fall outside the estimate. Structural preparation and replay can copy the document. These measurements do not establish an interactive latency or process memory bound.

Tests cover a 1,000-edit sequence, reachable and expired savepoints, redo branching, stable keys, selection, Freeze high-water and recovery. Independent review led to regressions for reallocated 1,024-row patterns, identical rows with distinct targets, generated IDs on retry, Save As, detached prompts, stale answers and unattended MCP and OSC. After a failed XML validation during Save or recovery, an edit that removes the last undo or redo repair must have reopenable XML. The guard starts on a known failure. It does not serialize every ordinary edit.

Compared the Electron [oversize dialog](../../../packages/blue-app/src/renderer/components/dialogs/OversizeProposalDialog.tsx) and the [GPUI prompt](../../../apps/blue-gpui/src/project/history_reset.rs) with the same synthetic 80 MiB edit on macOS in dark mode at 1200×768 and 100% and 900×650 and 120%, 2×. Electron’s destructive confirmation applies immediately. The native Mac sheet stayed 260×288 points in both captures. Cancel comes first and Allow Once requires a matching repeat in 30 seconds so stale I/O or a changed command cannot apply. Captured the native content view in a disposable harness. System chrome, physical keyboard and other OS prompts remain unverified.

The isolated locked desktop suite passed 2,151 tests with 125 opt-in cases skipped, both Clippy checks and the build. The Mac test linker warned about compact unwind size. In the integrated checkout, private native estimation tests passed and the project adapters passed the portable suite on native, Node WASM and Chromium WASM. The manifest inventories, governance tests and workspace lint passed.

## Phase 241 SMPTE display changes

The [timing edit](../../../rust/crates/blue-data/src/project/timing/editing.rs) validates the primary and optional secondary rulers together with a legal frame-rate and counting pair. A rate change alone preserves the ruler choices. Tests in [score timing](../../../rust/crates/blue-data/tests/score_timing_editing.rs) and [the differential cases](../../../rust/parity/score-timing.mjs) distinguish the project format from the local toolbar preferences. Invalid combinations, stale patches and repeated edits do not change history. All ten settings preserve authored coordinates through XML, undo and redo. The automation and interleaved audio fixtures protect nested timing, marker, media and automation content. Tests change the root format only.

[Time entry](../../../rust/crates/blue-data/src/project/timing/object_time.rs) rejects malformed labels and omitted drop frames. Tests exercise extended hours, rational rates, minute and ten-minute transitions and tempo changes. A typed TIME marker in 24 fps frame 02 stores 84 ms. Electron’s nearest 83 ms falls into frame 01 on reopen. This correction is limited to frame entry. The ramp round trip recognizes a whole millisecond only when conversion back gives the exact input beat. Existing markers, dragged values and subframe object positions do not get snapped by display edits.

See [desktop checks](../desktop-workbench/evidence.md#phase-241-smpte-editing) for the UI and remaining limits.

## Phase 252b Retain tempo anchors during edits

The [XML comparisons](../project-xml/evidence.md#phase-252b-musical-tempo-positions) cover retained bar-relative positions. `node rust/toolchain.mjs portable test --locked -p blue-data --test all score_timing_editing` passed 14 cases. A 60 → 120 ramp ends at bar 2 beat 1. Changing 4/4 to 7/8 moves that endpoint from beat 4 to 3.5. A placement authored at frame 132300 remains at that frame while its projected beat moves from 4 to 4.25. The tests check the placement key through edit, undo, rejected anchor removal, no-op, redo and canonical reload geometry. A beat-only BPM change retains the original fields. Removing a retained anchor with a beat-only edit fails before publication.

Adversarial review prompted the dependent frame test, preservation of the missing discriminator diagnostic, and an extreme 8 kHz case. Resolving a musical position through the meter alone avoids imposing a synthetic 44.1 kHz frame limit. The native checks cover bar 3,200,000,001 in 64/4 as well as conflicting, invalid and unsupported input. These changes introduce no new wire operation or editor. No release, platform or audible claims.

## Phase 252c Track arrangement

The [desktop study](../desktop-workbench/evidence.md#phase-252c-arrange-track-selections) exercises both entry types. The existing typed transform operation now accepts Track AudioClip keys alongside Track placements. Mixed Score and Track, duplicate, missing, stale or out-of-bounds targets fail as a whole. Planning checks every destination before publishing and swaps only authored starts. Ties retain row and interleaved slot order. Reverse reflects intervals. Align Center uses the occupied extent on Tracks. The ordinary Score retains its extreme centers and reverse-start ordering. Align Center, Align Right and Reverse calculate from original widths like Electron. A bounded excerpt that moves to a different tempo can consequently finish off the original alignment, without modifying its source or stretching it.

Follow the Leader uses each resolved Track destination end. A native regression moves a one-second Original from a 60 BPM portion to beat 1 at 120 BPM. The next entry starts at beat 3 across save, reload, undo and redo. Using the previous one-beat span as in Electron would overlap that excerpt. Earlier review also caught a frame rounding difference, an alignment no-op that discarded redo, and inconsistent projection, preview and source trim clocks. At a supported Global Score tempo of 120 with the project map off, an inward trim to beat 1.5 now keeps 0.75 seconds. Authored seconds positions remain on the project clock. This editing comparison does not lift the separate CSD compiler restriction on competing tempo sources.

`rust/crates/blue-data/tests/{selection,audio_clip_editing,clips_transfer}.rs` passed 49 focused native cases. The seven new `rust/parity/selections22.mjs` inputs compare six arrangements and a bounded Original case. Reference destinations come from the Electron algorithms. The live TypeScript model independently applies those coordinates and supplies XML, timeline, clip geometry and generation outcomes. Muted fixture Tracks avoid source access. Native and both WASM environments check canonical reopen. Rejection and inverse replay are separate tests. No new wire shape, media access, dependencies or helper responsibilities.

After independent review, `pnpm rust:verify` passed 997 XML, 624 CSD, 630 resource and 38 host comparisons per native Rust, Node WASM and Chromium WASM target. All 77 originals and 134 paths reopened. Host-free generation remained 27/77. `pnpm rust:ui:verify` passed 2,235 desktop tests with 126 opt-in cases skipped, both Clippy checks and the build. The focused 20-test run includes the additional savepoint and branch assertions. Workspace tests, lint, OpenSpec, inventory and whitespace checks passed on macOS.

## Phase 252d Track clip replacement

Selection replacement accepts one detached AudioClip XML payload and validated Track clip keys. Resolve source timing, expansion limits, interleaving and every destination before changing the project. A plain donor takes the destination's authored duration only when the resolved span agrees. An excerpt retains its bounds. A detached copy conveys no filesystem authorization. The desktop also checks its clipboard owner, as shown in the [menu comparison](../desktop-workbench/evidence.md#phase-252d-replace-track-audio).

Four focused native cases exercise disjoint keys and restoration through history, canonical reload, atomic failure, media bounds, Global Score tempo, positive endpoints and a 5 + 0.1 beat endpoint. The reference in rust/parity/selections22.mjs uses the live TypeScript AudioClip.copyFrom, placement setters and excerpt rule with the Rust slot policy for both plain and bounded clips. It does not invoke Electron's UI patch directly. The desktop comparison checks that separately. Unrelated entries keep their relative order, including mixed-object Tracks. Cross-kind replacement remains out of scope.

Independent review and the focused tests covered fractional duration rejection and stale targets. pnpm rust:verify passed, including 999 XML, 626 CSD and 630 resource cases on each of native Rust, Node WASM and Chromium WASM. Those totals span the entire corpus. They do not test audible media. pnpm test and pnpm lint passed. Original changes in the existing licensed scopes. No added assets, runtime, dependencies, helper responsibilities or notice changes.

## Phase 252e Prepared durations

The native selection adapter prepares one opaque operation with a document ID, monotonic revision and exact history state. Its inverse stores coordinates and target identities. Selection JSON, ordinary native edits and WASM retain the host-free contract. See the [desktop comparison](../desktop-workbench/evidence.md#phase-252e-authorized-objective-duration).

Eleven focused selection_objective tests include a nonzero start, mixed units and linked definitions, tied notes, muted and non-solo children, callback counts, refusal after an earlier success, cancellation, empty output, duplicate targets and a divergent clone at the same revision. The processor test matches the six-beat answer from the Electron score-object-test.test.ts example on a group at beat ten, using one deterministic processor reply for both a Score group and a Track beside unrelated audio. The latter extends the desktop path beyond Electron's direct Track patch. An actual bounded JavaScript host ran a synthetic three-beat child with permission. Missing permission and cancellation rejected it.

Review led to extra mono and stereo Frozen checks. Measurement has no output bus. File metadata must still agree, and the retained original stays inert. Scripted Machines preserve command line as data for allowed languages. External requests never reach the callback. Native controlled replies for Python, Clojure, JavaScript, processor and audio cases are independent of real Java and media qualification. A selected on-load child initializes before its score call. Electron may also initialize unrelated objects in its long-lived session. Rust deliberately does not run unrelated scripts during this command. A dependency on one can fail the measurement without changing project content.

pnpm rust:verify passed across native Rust, Node WASM and Chromium WASM, including 999 XML, 626 CSD and 630 resource cases per target. The 38 host CSD comparisons per target exercise existing generation. This new prepared edit is native only. pnpm test and pnpm lint passed. Original implementation and tests, no new dependencies, runtime services, Node requirements, packaging or notices.

## Phase 252h Mixed-meter durations

The native regression and live differential case reproduced a saved notation discrepancy at c28a6e6d4. A three-beat BBT duration at beat 3.75 was still stored as three beats after replacing 4/4 with 3/4 and then 7/8 at bar two. Electron's patch-score-time.ts first tries the onset meter. Six eighth-note beats decode to six quarter notes against the initial 3/4 meter, so Electron falls back to one bar. The positive control with 4/4 at bar two keeps the onset spelling of three beats even though one bar also works. Both now match.

Coverage includes four differential meter changes using live TypeScript data conversions, canonical XML, realtime and disk CSD, and native checks on Track clips alongside a SoundObject and marker. At a 7/8 then 4/4 destination, beat 3.75 becomes bar 2 beat 1 plus 25 hundredths. A 4.25-beat BBST span needs one bar, one beat and two sixteenths under the initial meter. A 1.25-beat BBT repeat needs two beats and 480 ticks. Tests check authored coordinates, stable keys, reload, undo and redo. The reference derives the fixture candidates from the TypeScript timing classes following the Electron command. It does not drive the Electron meter dialog.

Review added the onset positive control and a second failure that accepted a positive tick as zero at beat length 8388608. Both this and an unrepresentable odd tick in 6/8 now reject the whole edit to 4/4, preserving available redo. For durations and repeat points, review found that even such a tiny difference can add a complete final note. The 1048576/1073741824 and 2/5 regression examples verify one matching pitch in the original disk CSD and two for deliberately rounded periods. Meter changes now require identical resolved musical positions and spans. Standalone export also checks exact duration for repeating objects, including a phrase without an explicit repeat point at 59.99999999999997 BPM. Exact timing extends through nested children when their starts and lengths can determine an ancestor’s repeat. This tightens the initial [252f guard](../desktop-workbench/evidence.md#phase-252f-standalone-score-export). The change applies to explicit meter replacement for arranged placements. Loading, other resources and elapsed-time tempo anchors are separate.

All 19 native score-timing and 18 project library tests passed. Before the final nested guard, combined 252h and 253a runs passed `pnpm rust:verify` with 1,004 project XML and 631 CSD cases per target including Node and Chromium WASM, `pnpm rust:ui:verify` (2,253 active, 126 ignored), `pnpm test`, `pnpm lint` (126 warnings, zero errors) and whitespace checks. Three Electron tests timed out at five seconds during parallel compilation. All 42 tests in their files passed in isolation, followed by the full workspace on retry. Final nested-guard checks include the focused native cases, the all-target meter selection (31 XML and 24 CSD cases per target) and blue-data Clippy. This is model and generated-text evidence. No new physical playback or platform claims. Original implementation and tests, no license or dependency changes.

## Phase 253a Direct Pattern row Piano Rolls

The new `pattern_source_piano_roll` family requires both runtime keys of a direct row and source. The placement API still excludes row sources. The shared edit path checks document and revision, publishes a single reversible change and retains note identity across a row move and history. Duplicates receive different keys. The JS wrapper copies plain fields before serialization, rejects getter, toJSON, undefined, non-finite and boxed-template mutations, and retains explicit null on paste. Only a committed edit cancels a pending compile.

The original, host-free rust/fixtures/pattern-source-piano-roll.blue contains a placed roll and two rows with the same labels and different scale degrees. At steps zero and two, moving the second source note to local beat one changes the combined starts from 0, 0, 8, 8 to 0, 1, 8, 9. A fixed master volume identity makes the authored XML comparison deterministic. Live TypeScript, native Rust, Node WASM and Chromium WASM compare canonical reload, repeated events and realtime and disk CSD. Four native source tests cover ownership including a foreign document, stale target, addition, resize, delete, field edits, clipboard, row moves, unchanged sibling, no-op, redo after rejection, history branches and exact XML and note keys. WASM exercises the forward API. Native tests cover replay.

Combined verification with [252h](#phase-252h-mixed-meter-durations) passed 1,004 XML, 631 CSD and 630 resource cases per target. All 43 Node adapter tests passed with the WASM module required. `pnpm test` and `pnpm lint` passed on rerun. See the [desktop evidence](../desktop-workbench/evidence.md#phase-253a-pattern-row-piano-rolls) for interaction scope. Original GPL-3.0-or-later fixture and code with no dependency or licensing changes.

## Phase 253b Direct Clips bin Piano Rolls

`ProjectDocument::clips_piano_roll` resolves a direct roll using the captured scene, group, track and clip ID. `ClipsPianoRollPatch` adds document, revision and a typed note or settings operation. Placed and Pattern APIs remain separate. The editor prepares against a detached candidate. Accepted operations report a Clips change. Note keys stay private, move with the clip, return with a structural inverse and are fresh on duplication. History accounts for retained note identities.

- Four native cases in `rust/crates/blue-data/tests/piano_roll/clips.rs` exercise a same-name peer and placed roll, editing, stale and crossed identities, no-op and rejected edits, replay and canonical reload, slot moves, copies, scene duplication, replacement and Track/group removal. The underlying placed roll suite still covers group gestures and resize. These are shared operation tests, not a second reproduction of every gesture on every surface.
- `rust/fixtures/clip-source-piano-roll.blue` is an original host-free project. The comparison moves a single note of clip two from beat 0.5 to beat 1 and changes pitch. `rust/parity/piano-roll27.mjs`, `exercise.mjs` and the native probe compare saved XML and prepared launcher events with the live TypeScript model, including reloading. The initial fixture placed a note container in a root PolyObject, outside the existing shared playback profile. Moving it onto a root Track keeps a separate placed control and tests the supported launch route without changing playback eligibility.
- Native Rust, Node WASM and Chromium WASM each passed 1,005 project XML cases, 632 CSD cases, 465 playback/Live comparisons, 30 runtime comparisons, 630 resource cases and 38 host comparisons in `pnpm rust:verify`. The focused JS suite passed 44 tests, including slot validation and malformed patches. Desktop results are in [Clips bin Piano Rolls](../desktop-workbench/evidence.md#phase-253b-clips-bin-piano-rolls).
- Independent review led to stricter JavaScript record validation and cross-window draft and focus protections. Original GPL-3.0-or-later changes in the existing Rust, binding and test scopes. No external material, dependency, schema, packaging or desktop Node runtime change.

## Phase 253c Direct Blue Live cell Piano Rolls

[Blue-owned fixture](../../../rust/fixtures/blue-live-piano-roll.blue) with two same-name cells, GenericScore and an empty slot. The typed patch validates document, revision, slot, cell and note identity before using the shared note operations. A runtime owner distinguishes a Clips bin from a Live cell even when object and field IDs coincide. It is excluded from serialized projects and existing JS projections. Rust code constructing the projection directly must include its owner. The native binding, raw WASM operation, JS wrapper and declaration checks reject malformed and crossed inputs. [Model tests](../../../rust/crates/blue-data/tests/piano_roll/blue_live.rs) cover group operations, structural replay, stale targets and restored note identities. [Desktop evidence](../desktop-workbench/evidence.md#phase-253c-blue-live-cell-piano-rolls) records input, history, conflict and reopen.

Explicit selected-cell preparation changed the disabled cell's onset from 0.5 to 1 second and the pitch field from 261.625565 to 329.62755653413944 Hz. Enabled-set output was unchanged. Undo and redo restore the corresponding requests. The simulated input test `powered_live_roll_edits_keep_accepted_input_but_reject_late_preparations` guards active input while rejecting a superseded preparation. The existing preparation, Stop and repeat suites exercise the other session transitions. No new scheduling mode, device playback or audible claim. Further session work remains in Phase 259.

`pnpm rust:verify` passed, including 1,006 project XML cases, 632 CSD cases, 465 playback and Live pairs, 630 standalone resources and 38 host comparisons on native Rust, Node WASM and Chromium WASM. All 77 distinct examples across 134 paths load and reopen. Host-free generation remains at 27 of 77. `pnpm rust:ui:verify` passed with 2,275 desktop tests and 127 ignored, both Clippy passes and the build. `pnpm test`, `pnpm lint` (126 warnings, no errors), whitespace and strict OpenSpec checks passed. Adversarial reviews covered target collisions, focus, grid sizing, stale actions, history and live ownership. Original Rust, adapter and fixture changes within existing scopes. No new dependencies, licensed assets, helper responsibilities or packaged runtime changes.

## Phase 253d Piano Roll definition publication

The [native definition test](../../../rust/crates/blue-data/tests/piano_roll/resource.rs) edits a detached direct roll, validates the unchanged definition baseline and publishes common fields and notes through one shared replacement. Two linked Instances follow the definition. In both realtime and disk CSD the linked pitches changed from 261.625565 Hz to 293.664768 Hz at 0 and 4 seconds. The independent copy stayed at 261.625565 Hz at 8.5 seconds. The linked phrases normalize the first event to their placement origins. Event durations of 0.5 seconds and the 0.125 and 7 fields were preserved. Project undo, redo and canonical reload check XML and both profiles. The [live TypeScript comparison](../../../rust/parity/piano-roll27.mjs) evaluates corresponding before and after fixtures across native, Node and Chromium. It does not drive item Save through WASM. The detached draft is a Rust API and introduces no JS operation or project schema.

A draft has its own target, revision and note keys. Its undo and redo together are bounded to 200 actions and 64 MiB of estimated action data. Adversarial review found that a paste can retain compact indices yet need whole notes when reversed. The revised budget reserves the larger direction before accepting. A small injected limit covers rejection without destroying redo, exact fit and oldest-first eviction. [Desktop checks](../desktop-workbench/evidence.md#phase-253d-linked-project-piano-rolls) cover draft resolution and simulated playback separately.

`pnpm rust:verify` passed on all three targets with 1,008 project XML cases, 634 CSD cases, 465 playback and Live pairs, 630 standalone resources and 38 host comparisons. All 77 distinct bundled originals across 134 paths load and reopen. Host-free generation remains at 27. `pnpm rust:ui:verify` passed with 2,288 ordinary tests, 127 ignored, Clippy and build. `pnpm test`, `pnpm lint` (126 warnings, no errors), strict OpenSpec and whitespace checks passed. Original Blue code and fixture under existing terms, no new dependencies, notices, helper or packaging changes.

## Phase 253e Standalone user Piano Rolls

The 253d ResourcePianoRoll draft and [its tests](../../../rust/crates/blue-data/tests/piano_roll/resource.rs) already cover direct payloads, stale keys, typed note edits, cancel, no-op, rejected edits, replay, branching, empty rolls and canonical reload. A standalone clock now keeps the active composition's tempo and meter out of a user resource. No new JS mutation or WASM wire type is needed. Project copies use the existing typed transfer.

The live library-interop.mjs comparison creates same-name user phrases with Electron, modifies the second via Rust, then reopens in Electron. Its name, note start 1.5 and scale degree 2 match live TypeScript XML in full including tuning, templates and custom fields. The sibling remains unchanged. An equivalent scalar spelling leaves the original noncanonical XML bytes, node revision and redo intact. The GPUI transfer test checks project history, XML and generated profiles after another library edit.

Verification on macOS included the live Electron ↔ Rust SQLite comparison, native library tests, 63 focused GPUI cases, 2,302 full-suite desktop tests (127 ignored) and both Clippy runs, build, workspace tests, lint (126 existing warnings, zero errors), strict delivery, parity and whitespace checks. Native, Node WASM and Chromium WASM passed 1,008 project XML, 634 CSD, 630 standalone resource, 465 playback and Blue Live, 30 runtime and 38 host comparisons each. All 77 originals across 134 paths loaded and reopened. SQLite write tests are native. The WASM checks cover the portable contracts. Independent review and fixes are recorded with the [desktop evidence](../desktop-workbench/evidence.md#phase-253e-user-library-piano-rolls). Original changes and Blue-owned fixtures stay in their existing license scopes. No dependencies, notices, packaging or runtime services changed.

## Phase 254a Detached instrument opcodes

The detached resource identifies each private definition by immutable owner and ordinal, including exact duplicates. Each edit verifies that identity and the original declaration. Root fields and all changed bodies and comments are prepared together and checked on reload before one SQLite write. A clone of the immutable resource retains identity. A separately loaded copy does not. The editor never writes through a project instrument or asks to execute its code.

The three detached_bsb cases in library_instruments_effects.rs cover plain and overloaded definitions, exact duplicates, invalid text, repeated or stale targets, field composition, and independent copies before and after an edit. Realtime and disk CSD assertions inspect the original and changed VoiceTone bodies and their respective calls, including replay and reload. The live library-interop.mjs case begins with Electron's instrument, changes its private oscillator and comments in Rust, compares exact payloads and classification, rejects a stale writer and reopens a subsequent Electron revision in Rust. The initial comparison assigned the Electron editor hash to the native writer. Corrected the fixture to call the live classifier’s stableTextHash on the complete native XML and to mirror editor-session-service.ts on Electron resave. Both fields and the full payload are checked again on Rust reopen. No format or storage change was needed. The dedicated mutation and store checks are native. The existing native, Node WASM and Chromium WASM suites verify the unchanged shared serialization and generation contracts. No new JS operation or audio evidence is claimed.

The full desktop run passed 2,315 tests with 127 opt-in tests ignored, both Clippy checks and build. The portable suite, live SQLite comparison, workspace tests, lint, strict OpenSpec checks, parity inventory and whitespace checks passed. Original code and existing Blue-owned synthetic material in existing license scopes. No new dependency, distribution, host authority or Node requirement. See [desktop comparison, review fixes and remaining scope](../desktop-workbench/evidence.md#phase-254a-private-library-opcodes).

## Phase 254c Detached knob bindings

The immutable resource owns each validated instrument knob target. The draft authenticates a separate, monotonically advancing generation for each accepted gesture or history step. No project or runtime parameter write is needed. An unchanged widget preserves even a different saved fixed parameter value. A real manual change preserves curve resolution, points, colors and presets. Rejection covers nonfinite values, bounds, duplicate edits, foreign resources, disabled automation eligibility, missing and ambiguous bindings and automated parameters.

Eight focused native tests include library_instrument_automation.rs and library_instruments_effects.rs. A 0.37 pan change preserves a 0.05 automation resolution and both curves. The transfer study gives an original and a revised user instrument independent widget and parameter identities, checks 440 and 660 assignments and effective VoiceTone calls in disk and realtime generation, then recalls High and Base independently with undo, redo, savepoint and reload checks. The database harness exercises Electron-created items, native knob-only and combined writes, writer-specific hashes and revisions, rejection of stale writes, Electron resave and Rust reopening on the same disposable profile. All 21 native library checks and live interoperability passed.

The full portable suite passed 1,008 XML, 634 CSD, 465 playback and Blue Live, 30 runtime, five optional meter, 636 standalone and 38 host CSD comparisons per native, Node WASM and Chromium WASM target. New WASM cases compare resource XML after TypeScript edits. Direct detached editing and transfer operations were tested natively. No new WASM editing API. Desktop verification passed 2,331 tests with 128 opt-in cases skipped, Clippy, formatting and build. Workspace tests, lint, OpenSpec and whitespace checks passed. Independent review added the divergent fixed-value, eligibility, generation, two-profile transfer and focus checks. Original Rust and Blue-owned fixtures, no new licensing, dependencies, storage migration, Node launches or helper responsibilities. See [desktop interaction and measured sound](../desktop-workbench/evidence.md#phase-254c-library-instrument-knobs).

## Phase 254d1 Independent effect opcodes

Private editor targets identify the immutable owner, ordered occurrence and original declaration. Clones of a resource share that owner, while a new read of identical XML creates a separate owner. A combined save validates the detached candidate, including optional parent Code and changes to port counts, before publishing a single replacement. Duplicate targets, foreign declarations, invalid text and out-of-range ports leave the original intact.

Three focused native effect tests in library_instruments_effects.rs cover duplicate occurrences, unchanged sibling and automation data, structural reload and typed insertion in the Master pre and post chains. Undo restores the one-copy XML, redo restores the new private identity, and save and reopen preserve distinct bodies. After review the test checks the actual LocalGain and uniqueUDO0 calls inside their respective blueEffect wrappers and verifies all four mixer calls in order for both disk and realtime generation. This is typed project and generated-text evidence. Effect knob and measured PCM checks have their own slice.

Full native, Node WASM and Chromium WASM verification passed, including the existing live TypeScript comparisons. New typed effect edits are native tests. The 21 library checks and live Electron and Rust SQLite interoperability suite passed. The latter verifies the shared storage contract without asserting a new Electron private-effect write case. Desktop verification passed 2,336 tests with 128 opt-in cases skipped, formatting, Clippy and build. Workspace tests, lint, OpenSpec and whitespace checks passed. Original work within the existing license scopes with synthetic fixtures. No new dependencies, notices, Node launches or helper responsibilities. See [desktop and visual evidence](../desktop-workbench/evidence.md#phase-254d1-library-effect-opcodes).

## Phase 254d2 Detached effect bindings

The resource editor checks the immutable owning effect or instrument before applying a manual knob edit to a detached candidate. A duplicate target, stale owner, ineligible binding, invalid value or rejected companion field cannot publish a partial edit. The new native cases in `rust/crates/blue-data/tests/library_instruments_effects.rs` check exact no-ops, independent widget and fixed parameter values, identity, dormant automation points, private opcode edits and canonical reload. All 12 focused native cases passed. The [desktop effect study](../desktop-workbench/evidence.md#phase-254d2-library-effect-knobs) covers the resulting two-insert WAV and saved project graph.

`pnpm rust:verify` passed on native Rust, Node WASM and Chromium WASM, including 1,008 XML, 634 CSD, 636 standalone resource and 38 host CSD comparisons per target. All 77 distinct originals across 134 paths loaded and reopened. The new detached Rust edit is exercised directly on native Rust. No new JS editing contract was introduced. Workspace tests, lint, library interoperability, OpenSpec and whitespace checks passed. Original code and existing project fixtures only. No license, asset, dependency, storage schema, helper or packaging change.

## Phase 254g Library BlueX7 voices

- A detached BlueX7 resource exposes Algorithm 1–32, Feedback 0–7 and Key Transpose −24…+24 semitones (stored 0–48). Reuse the instrument’s SetControl validation and reversible voice change on a detached candidate. Apply changes together with validated metadata, retaining parameter identities and the matching voice fields. Invalid numbers, duplicate edits, changes to automated controls and foreign fields reject the whole candidate. The baseline resource is immutable.
- The native tests in `tests/library_instruments_effects.rs` retain authored automation, reject a mixed invalid batch, cover edge values, transfer two independent instrument copies and check undo, redo, history state, stable keys and canonical reload. Each realtime and disk instrument block must dispatch to its own algorithm number. The tests check the initialization symbols and adjustments for slots 134, 135 and 144, including subtraction of one at slot 134. An independent review exposed a weaker prefix-only check here.
- [Desktop and SQLite evidence](../desktop-workbench/evidence.md#phase-254g-library-bluex7-voices) uses the actual before and after payloads. `pnpm rust:verify` passed on native Rust, Node WASM and Chromium WASM, including 1,008 XML, 634 CSD and 636 standalone resource cases, 465 playback and Blue Live comparisons, 30 runtime, five optional metering and 38 host CSD comparisons per target. All 77 originals across 134 paths loaded and reopened. Host-free generation remained 27/77. The new edit checks run natively. The existing TypeScript and WASM comparisons exercise serialization and generation, with no new wire command or audio-equivalence claim. No dependency or asset change.

## Phase 257d Tracker Freeze

The selected root [TrackerObject](../../../rust/fixtures/tracker-freeze.blue) uses the same isolated render and reversible Frozen wrapper as a supported Score placement. The fixture adapts Blue's own sine study and adds a second test signal with the same label. A global Score statement still prevents isolation. This change adds no nested, shared or processed-context eligibility.

[Native model checks](../../../rust/crates/blue-data/tests/freeze.rs) compare the isolated grid row at one second with the full project row at three seconds. The other signal is absent from the isolated render. The tests check sibling and placement identity, rejection of a stale inverse, undo, redo and restoration after reloading the wrapper. The recovered XML and both CSD profiles match the originals. [The parity cases](../../../rust/parity/tracker9.mjs) compare the authored source against live TypeScript on native Rust, Node WASM and Chromium WASM. The constructed wrapper comparison is XML only. See [desktop and offline evidence](../desktop-workbench/evidence.md#phase-257d-tracker-freeze) for the measured render.

## Phase 259a Live Pattern rows

The [document patch](../../../rust/crates/blue-data/src/project/auxiliary/pattern_grid.rs) validates a Live slot and ID, document and revision before changing a Pattern row. A Score key and a saved Live ID cannot stand in for one another. [Atomic history tests](../../../rust/crates/blue-data/tests/pattern_grid.rs) check disabled and enabled namesakes, a moved cell, stale requests and reversible painting. The [JavaScript wrapper](../../../rust/js/README.md) supplies blueLivePatternGrid and applyBlueLivePatternGrid. Native Rust, Node and Chromium comparison uses the [Blue Live fixtures](../../../rust/parity/blue-live.mjs). The [desktop evidence](../desktop-workbench/evidence.md#phase-259a-live-pattern-rows) covers focus and draft submission.

## Phase 259b Literal Machine triggers

Blue Live now admits a direct Machine with literal Csound Score output. The [trigger](../../../rust/crates/blue-data/src/project/auxiliary/trigger.rs) checks the requested cells before asking for grants. A Machine cannot invoke scripts, combine with scripted siblings in either order, name a private voice or bypass managed instrument admission. Authored p1 must be numeric and positive. After processing, the integer part must name an enabled, nonempty numbered instrument from 1 through 32767. Fractional instance suffixes survive.

The [live TypeScript comparisons](../../../rust/parity/blue-live.mjs) cover selection, ordering, Live tempo, quoted fields and canonical reload across native Rust, Node WASM and Chromium WASM. [Native tests](../../../rust/crates/blue-data/tests/blue_live_generation.rs) cover inactive scripts, processor retargeting, private and invalid targets. Desktop checks cover ineligible batches before permission requests, Repeat, cancellation and power loss. Existing Clips checks protect its distinct private target rules.

A [paced-null desktop test](../../../apps/blue-gpui/src/workbench/docking_test/server_playback/live_cells.rs) mixed a 660 Hz Machine and 440 Hz GenericScore without grants. The half-second capture checks both components and a 550 Hz control band. The test uses a real local release engine on macOS arm64. No device playback or Machine editor claim.

Passed `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm test`, `pnpm lint`. The ordinary desktop run passed 2,464 tests and skipped 138 opt-in tests.

## Phase 259c Live recording repair

[Discovery and reversible repair](../../../rust/crates/blue-data/src/project/score/audio_repair.rs) walk Blue Live cells in the same order for reading and writing. The existing Score, shared definition and Clips walks retain their order. [Model checks](../../../rust/crates/blue-data/tests/audio_repair.rs) exercise path sharing, nested and disabled cells, a rejected combined patch, dirty state, stable identities, undo, redo and canonical reopening.

Electron’s [discovery](../../../packages/blue-app/src/main/missing-audio-assets.ts) is narrower. Rust includes retained Live paths so editing a moved project can restore a recording even when the cell is disabled. The [comparison](../../../rust/parity/blue-live.mjs) uses equivalent explicit TypeScript edits and checks canonical output and unaffected generated notes on native Rust and both WASM targets. [Desktop evidence](../desktop-workbench/evidence.md#phase-259c-live-recording-repair) covers consent and trigger refusal.

## Phase 262a. Positioned Mixer moves

At `a4997b267` Rust could reorder entries and move Sends to another chain, but it lacked Electron [ChannelStrip](../../../packages/blue-app/src/renderer/components/workbench/panels/mixer/ChannelStrip.tsx)'s general move to a specific gap. [MoveEntryTo](../../../rust/crates/blue-data/src/project/mixer/editing.rs) takes the destination index before removal, including the gap after the last row. Removing the source adjusts that index just once. Moving into either adjacent gap is a no-op. One inverse restores the original entry and key. Separate copies keep their own identities.

[Portable tests](../../../rust/crates/blue-data/tests/mixer_sends.rs) cover effects and Sends, Pre and Post, aliases, parameter and automation ownership, gate rebinding, stale moves, history and invalid routing. Independent review exposed disabled and shadowed opcodes, position-dependent generated calls and direct or transitive bus writes that could move after the bus drains. The guard rejects unsafe orders before publication, including through project, global or instrument opcodes. See [audible rack protection](../desktop-workbench/evidence.md#phase-262a-audible-rack-protection) for a fenced deletion and deferred bypass.

[TypeScript comparisons](../../../rust/parity/mixer52.mjs) exercise chained moves, rejection, history, saved order and generated content. The JS contract includes type checks and invalid wire cases. 146 focused model cases, two focused desktop cases, one named silent engine case, `pnpm rust:verify` (1,023 project XML and 644 CSD comparisons on each of native, Node WASM and Chromium WASM), `pnpm rust:ui:verify` (2,486 passed) and lint passed. Original implementation, existing licenses, unchanged dependencies, XML format, engine protocol and packaging.

## Phase 269 Mixer history classification

The exhaustive `mixer_live_classes` suite exercises each Mixer operation and its inverse and redo. A distinct structural classification keeps additions, moves and removals eligible on the new routing companion without upgrading unrelated compiled work. The desktop still requires replay on fixed layouts. The command and capture tests in [Score routing](../desktop-workbench/evidence.md#phase-269-score-routing-commands) distinguish authored identity from physical route lifetimes. No serialization changes.

## Phase 295 Atomic linked Mixer edits

Phase 217 identified a failure inside a malformed linked edit, without a known public way to produce the malformed plan. `mixer/linked.rs` stages the ordered plan, the affected owner and the runtime index before publishing any of them. Arrangement and Track removals use that boundary for nonempty channel plans. Existing compound operations reuse it. Unlinked edits keep their prior paths. The index retains the same monotonic allocator. This costs a temporary project and index copy, in addition to any desktop history staging. History still retains compact inverses. Peak cost on large linked projects has not been measured.

The new tests inject a stale channel step after a real first change. They compare XML, runtime targets, the Mixer snapshot, keyed timeline, revision and history position across failed edits, failed Undo and failed Redo. Fixtures include an automation reference and interleaved Track and Clip ownership. The linked rename code already resolves both owners before swapping either name. Coverage checks rejection with a missing target and Undo with two distinct original names. No XML or history protocol changes. Original Rust work under the existing licenses.

After review the test also submits a fresh failing edit against the current revision with Redo pending, then exercises the original Redo. The desktop test checks selection, undo-to-clean and Redo on an ambiguous real Track association. The fault injection is confined to the portable tests.

On macOS, `pnpm rust:verify` passed across native, Node WASM and Chromium WASM. The three rejection tests, 34 Arrangement and Score layout tests and the desktop session check passed. `pnpm rust:ui:verify` passed 2,666 enabled tests, with 190 opt-ins excluded. Lint, strict OpenSpec and whitespace checks passed. No Linux or Windows rerun for this increment.

## Phase 305b Ordered Mixer entry paste

Compare Electron’s [patch validation](../../../packages/blue-app/src/shared/project-editor/patch-document.ts#L485), [insertion](../../../packages/blue-app/src/shared/project-editor/patch-mixer-bluelive.ts#L920) and [mixed history case](../../../packages/blue-app/src/main/live-mixer-history.integration.test.ts#L391) at 1f019e024. Rust accepts a nonempty typed list of project transfers on one tap. A missing anchor appends. A supplied key must still name an entry on the same owner and tap. A disappearing anchor cannot turn into an append by index clamping.

`project/mixer/editing/paste.rs` prepares all copies before a single reservation of runtime keys. It shares parameter and widget reservations, rekeys private opcodes, preserves effect curves and keeps copied Send automation disabled at the stored manual amount. A compact inverse detaches only the inserted range, restoring the same entries and opcode keys on Redo. The normal project history tracks the saved state, retained size, branch authority and structural live classification.

**Review.** Checking one transfer at a time missed changes to the order of existing Subchannel writers and generated wrapper bindings. The complete projected order now covers inserted and surviving writers, called definitions and ordinary and closed-gate compilation. Tests cover a Send-only dependency inversion, a writer pasted onto its own or a later processing site, and a caller of `blueEffect0` that would silently receive the wrong gain. Existing wrappers with changed owners receive the stricter reference check. New names use the existing concrete-call insertion rule. Sends preserving Subchannel order do not require resolving unrelated includes. No project script or include is executed by these tests.

**Verification on macOS.** Nine ordered-paste tests and two live-classification checks passed, as did the allocation exhaustion test and a broader 49-test Send and opcode filter. Cases include a wrong tap, rollback on a later bad member, branch-after-Undo, independent widget, parameter and private opcode IDs, an enabled effect curve, rename, removal and replacement of the same named destination, XML and disk CSD reload. The JS check keeps pending compilation valid after a rejected group and cancels it on acceptance.

`pnpm rust:verify` passed 1,024 XML, 645 CSD and 636 standalone cases per target (native Rust, Node WASM and Chromium WASM). The new differential case inserts two copies each of the Pass effect and a Send between existing entries. The reference uses live TypeScript model copies and one ordered splice. It does not exercise the Electron renderer or engine. All 77 distinct originals and 134 paths loaded and reopened. Host-free generation remains 27/77. All 108 JS checks passed. `pnpm rust:ui:verify` passed 2,691 tests with 195 ignored plus build and Clippy. `pnpm test`, `pnpm lint` and whitespace checks passed. Independent re-review found no remaining blockers. No dependencies, notices, packaging, production helpers or grants changed. No physical device or other OS run. Phase 305c addresses live adoption.

## Phase 305f Ordered Mixer dependency proof

Electron `packages/blue-app/src/main/live-mixer-reconciliation.ts` near lines 450–499 tracks pending successors. Rust keeps the actual runtime keys of the most recent eligible placement and the predecessor publication on the document. The pass can track a single pending dependency and one detached copy of the move. Only an explicit consecutive paste, cross-strip move before that insert, group before the mover and removal of the same insert releases it. The original revision, retained owners and Send remain intact, with no invented project history entry. This change introduces no user-facing command or execution grant.

Adversarial review found two gaps. First, folding Undo and Redo on a clone could reconstruct a revisitable history token and revision. The publication token now changes even on a return to that state. A compiled plan retains its own original token outside serialization. Second, folding or applying new-project defaults could mutate a detached move. Both are barred alongside submit and replay. A successful replacement load starts a different document. The tests in `rust/crates/blue-data/src/project/mixer/dependency/tests.rs` exercise one, two and five copied effects, wrong anchors, missing steps, clone branches, replay, folding, the engine starting token and the released move's isolation from the authored XML and history. The model does not decide whether audio can accept these edits.

Five focused model tests and `pnpm rust:verify` passed on Apple silicon, including 1,024 project XML and 645 CSD cases per native, Node WASM and Chromium WASM target. `pnpm test`, `pnpm lint`, strict OpenSpec and whitespace checks passed. The proof is internal to Rust and leaves the WASM interface unchanged. The new code is original under the existing license, with no new dependencies, assets, notices or runtime services.

## Phase 305f3 Prove explicit Mixer correction

A corrected effect can unblock a prior move. Electron's `live-mixer-playback.integration.test.ts` from 2472 tests waiting edits across correction, deletion and initialization in separate cases. The Rust proof in `project/mixer/dependency.rs` is limited to an explicit definition edit changing the code of the original middle insert after the proven move and group. The history and runtime owners stay with the project. Only the pass can decide whether the insert was locally excluded and whether each placement can still be used.

The model retains one detached image of the move with the anchor still present. To correct, it reconstructs the earlier insertion from that same image by restoring the mover to its captured origin, then validates the new definition on both images. Each gets a separate detached history identity, publication and allocator. They carry the original placement revisions for ordered delivery. Neither rewrites an earlier authored document. Removal still releases only the move without the blocker.

Tests cover the two original placements and final group, one or multiple copies, stable keys, branch and replay rejection, wrong targets, batched changes, metadata-only edits, invalid definitions and the removal regression. Independent review identified that comparing entry names after Undo could miss retained code. The test now compares the complete original effect snapshot after Undo and the corrected source after Redo.

All eight focused model tests, strict model Clippy, `pnpm rust:verify`, `pnpm lint`, strict OpenSpec and whitespace checks passed. The native, Node WASM and Chromium WASM checks included 1,024 XML, 645 CSD and 636 resource comparisons per target. All 77 unique originals across 134 paths still load and reopen. The placement proof itself is Rust-only and changes no WASM contract. No new runtime dependency, Node entry point or licensing change. Actual pass delivery and audio qualification are separate.

## Phase 305f5 Independent Mixer placement proof

Electron's `packages/blue-app/src/main/live-mixer-playback.integration.test.ts` around 2699–2727 inserts another processor after the blocked operations and waits for a receipt before resolving the original issue. The Rust model uses one compatible paste on a chain disjoint from both the move source and destination. It checks both sides of the inserted key against the frozen move, then checks the splice containing the waiting group. In a detached routing image it removes the exact group members, restores the mover and removes the blocked anchor. The authored project does not change.

Only the move image is retained while waiting. The independent delivery uses the slot of the first locally excluded paste. The corrected anchor if needed uses the next slot, the move uses the group's slot and the final image uses the real resolution revision. Those slots give an order to detached views. They never stand in for the project's publication identity, a receipt or a change to history. The pass must separately prove that no earlier delivery consumed these slots.

The cases in `project/mixer/dependency/tests.rs` cover insertion after an entry, append, disjoint chain continuity, removal and correction, projection isolation and inability to reuse the proof after replay, overlap or a second independent change. Review caught an empty Master Pre in the negative fixture. All cases now copy the source's populated Post chain. Existing correction and removal without the independent paste keep their previous order.

All ten focused model tests, `pnpm rust:verify`, `pnpm test` and `pnpm lint` passed on macOS. The portable checks include native, Node and Chromium WASM comparisons. No serialized representation, public wire format, dependency, packaged asset or helper responsibility changed. These original Rust changes establish the projection proof. Phase 305f6 checks actual worker authorization and sound separately.

## Phase 305g Before row Mixer insertion

Electron's `packages/blue-app/src/renderer/components/workbench/panels/mixer/ChannelStrip.tsx` at 34c2ed541 allows insertion before row zero. An optional after-anchor already means append when absent. The new `pasteEffectBefore` requires an entry identity, resolves its channel and tap, and shares the original transfer validation, fresh identity allocation and inverse. It avoids a separate move, a second revision and any publication between those operations. Existing after and append requests retain their meaning.

`effect_transfer.rs` and `mixer_live_classes.rs` exercise independent copies, invalid positions, replay and classification. The pending-placement tests match equivalent interior boundaries and distinguish first-row placement from the interior anchor that can start a dependency proof. A separate insertion in front of the first row on a disjoint chain can participate in an existing proof. These are projection checks. The host remains responsible for confirming sound.

The JS types and adapter check the required anchor. The differential Mixer exercise binds the new entry and then edits its copied control. It compares to TypeScript's chain insertion by index and checks rejection of an anchor on the wrong chain. No project XML, desktop runtime dependency, packaging or third-party material changes.

`pnpm rust:verify`, `pnpm lint` and `pnpm test` passed on macOS. Native Rust, Node WASM and Chromium WASM each passed 1,024 project XML, 645 generation and 636 standalone cases. All 77 distinct bundled originals across 134 paths loaded and reopened. Host-free generation remains 27 distinct originals. Independent review identified no further blockers in the integrated model or JS adapters.

## Phase 305f9 Superseded Mixer moves

Electron at 791cae4fb, `packages/blue-app/src/main/live-mixer-playback.integration.test.ts` lines 2645–2692, tests cutting and removing a processor after two waiting moves. Only a locally excluded single paste at the end of a populated Post chain can begin this new sequence. The same-strip branch cannot borrow authority from an interior cross-strip placement. Each move must address the next slot immediately before the unavailable entry. Only removing the first mover can isolate the removal view.

Review identified a restriction to one original order and one move command. The new tests cover both MoveEntry and MoveEntryTo and survivors from either side of the removed processor. The survivor’s Pre position is sampled when its move occurs, after the other processor has already left. Thus no index adjustment or original-order restriction is required. Restoring that position on a detached view and dropping the anchor projects only the desired removal. Resolving by deleting the anchor needs no intermediate graph. A single explicit code correction requires the corrected paste before applying the remaining move. The model allocates neither a new history entry nor a new entry identity.

Sixteen focused placement proof tests passed, including ordered correction, removal, stale branches, disabled movers, wrong targets, detached view immutability, canonical XML and Undo/Redo. A projection carries no history replay authority. This phase makes no live desktop, native failure recovery or hardware claim. Original Rust only, with no changes to project serialization, dependencies, runtime grants, Node boundaries or distribution.

Final `pnpm rust:verify` passed after the order fix. Native Rust, Node WASM and Chromium WASM each passed 1,024 XML and 645 CSD cases. The pinned host-free generation manifest remained at 27 of 77 distinct originals across 46 of 134 paths.
