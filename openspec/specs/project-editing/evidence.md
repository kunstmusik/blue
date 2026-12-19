# Project editing evidence

## Ownership and identity

[ProjectDocument](../../../rust/crates/blue-data/src/project/editing.rs) owns the current project, a load identity and a revision. A successful load allocates a new identity even for identical XML or a reused prefix within one runtime. Hosts supply a fresh prefix across runtimes. History copies retain the same logical identity. Nothing about selection, drafts or history is serialized.

`score_targets` walks the score groups in document order, including nested PolyObjects, pattern rows and tracks. An opaque ID identifies a GenericScore within the loaded document. Equal labels are allowed. A [document index](../../../rust/crates/blue-data/src/project/editing/identity.rs) maps each runtime key to its parent and current position. Library definitions, clips and Live objects are outside this selection.

A draft captures `document`, `revision`, `target` and its initial text before input begins. Applying a valid patch returns an inverse at the new revision. Invalid XML text, unknown IDs, a different load or an old revision fail before changing any field. The first-score convenience call resolves through the same path. [JS](../../../rust/js/README.md) returns detached data, invalidates pending compilation on success and preserves it on rejection. The desktop history owner passes a trusted inverse to [replay](../../../rust/crates/blue-data/src/project/operation.rs). The document checks the history state before travel. Never rebase an incoming patch to bypass validation.

## Typed command rejection and history

Native callers can distinguish [edit errors](../../../rust/crates/blue-data/src/project/editing/error.rs) without comparing display strings. Public commands carry user intent and semantic labels. [Undo records](../../../rust/crates/blue-data/src/project/operation.rs) keep restoration private. The owning history checks the document before the expected history state. A foreign record and an obsolete branch produce distinct errors. Transport uses the same operation path as the other durable commands.

At the [development review](../rust-development/evidence.md#rust-editing-and-desktop-review), the [operation tests](../../../rust/crates/blue-data/tests/operations.rs) and [target tests](../../../rust/crates/blue-data/tests/targets.rs) covered refusal without mutation, replay, undo and redo. The [JS tests](../../../rust/js/index.test.mjs) cover the named-field contract. Undocumented positional arrays for text edits and their envelopes now fail. The documented payloads and error messages remain compatible. Rejection preserves revision, XML and pending generation.

## Desktop session

[ProjectSession](../../../apps/blue-gpui/src/project/session.rs) coordinates the loaded project, history, generation and [ProjectFile](../../../apps/blue-gpui/src/project/file.rs) publication. [ProjectDetails](../../../apps/blue-gpui/src/project/details.rs) renders the inspector. See the [current ownership map](../../../docs/modularization.md#rust-and-gpui-ownership).

The [GPUI project editor](../../../apps/blue-gpui/src/project.rs) owns one selected draft. Switching applies, discards or cancels. Cancel restores focus. Replies from an old prompt cannot replace newer input. The [history owner](../../../apps/blue-gpui/src/history.rs) records combined title, score and instrument changes as one semantic edit and tracks the last saved state independently of the revision counter. A new edit clears redo. Commit, undo and redo stop active playback and regenerate the display from the committed document. Selection and discarded drafts leave playback alone. A failed regeneration disables playback. The [save contract](../host-execution/evidence.md#edit-and-save-lifetime) still applies.

## Verification

Use the [disposable-copy walkthrough](../../../apps/blue-gpui/README.md#preview-and-edit-blue-projects) with [targets.blue](../../../rust/crates/blue-data/tests/targets.blue). Two scores named Sine Phrase start with 440 Hz and 550 Hz. Edit the second to 660 Hz. Verify the selected text, cancel, apply, undo, redo, external file conflict and save and reopen. The [rendered tests](../../../apps/blue-gpui/src/workbench/docking_test.rs) also cover late replies and playback invalidation.

- The two tested rem baselines of 14 px and 18 px produce 28 px and 36 px rows. GPUI resolves `rems(2.)` against the window once for the painted row and its hitbox. Tests select both visible row centers. There are no new device-sized controls. Keep timeline, piano roll and editor zoom independent when implementing application zoom.
- Native Rust, Node WASM and Chromium WASM compare XML and full CSD through the nested edit and reversal against TypeScript. [Offline Blue Engine renders](../csd-generation/evidence.md#verification) confirm the first phrase stays unchanged and only the second phrase sounds different.
- The locked macOS build and 23 GPUI tests passed. The unsigned app opened a 1,108 × 750 window on the disposable project and closed cleanly. Desktop inspection timed out. Interaction coverage came from automated GPUI tests. The two opt-in audio-device tests were skipped.

The behavioral references are Java [GenericScore](https://github.com/kunstmusik/blue/blob/3ca3f40579c48a023299a68130d8ab6b9e950974/blue-core/src/main/java/blue/soundObject/GenericScore.java) and the [TypeScript score reader](../../../packages/blue-data/src/sound-objects/generic-score.ts) at Blue `6836632ac`. The fixture derives from the repository's [GPL sine example](../../../skills/blue-projects/assets/example.blue). The changes use Blue's existing GPL scope and [MIT notice](../../../rust/LICENSE-blue-data-MIT). No Java source or new runtime dependency was incorporated.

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

The [native cases](../../../rust/crates/blue-data/tests/piano_roll.rs) and [live TypeScript checks](../../../rust/parity/piano-roll27.mjs) use the original [piano roll example](../../../examples/soundObjects/pianoRoll.blue) and a transposed variant. The three same-name placements retain distinct identities. Moving one note in the roll starting at beat 5 changes exactly one event in both profiles. Its local start of 0.5 maps to beat 5.375 after scaling. Compare the entire XML, detached notes, load diagnostics and complete CSDs again after canonical reload. The comparison aligns only the known generated mixer parameter identifiers. It leaves authored IDs unchanged.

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

[Native tests](../../../rust/crates/blue-data/tests/piano_roll.rs) cover exact inverse replay, nested fields and overrides, restoring a historical zero duration, saving and reloading a start of −0.25 with duration 1/64, and rejecting malformed, stale, nonfinite and collapsed edits. [JS tests](../../../rust/js/index.test.mjs) cover the raw WASM call and wrapper. Only a committed change cancels pending compilation. [Desktop verification](../desktop-workbench/evidence.md#phase-28-piano-roll-note-resizing) covers history across saves, branching, failed publication and playback invalidation.

All nine native piano roll tests passed. The focused `placed PianoRoll` run passed nine XML and nine CSD comparisons per target, including six placed-roll cases and three prerequisites. In `pnpm rust:verify`, native Rust, Node WASM and Chromium WASM each passed 69 timing, 338 XML, 213 CSD, 202 playback and Blue Live pairs, 30 runtime pairs, 114 standalone resource and 14 host CSD checks. All 25 JS tests passed. Original and canonical reloads still accept 134/134 paths (77/77 distinct projects). Without external hosts, 46 paths (27 distinct projects) generate both CSD profiles.

## Phase 29 piano roll note creation and removal

At `c1a94be84`, note movement and resizing addressed ordered notes at a captured revision. The [identity index](../../../rust/crates/blue-data/src/project/editing/identity.rs) now carries a compact sequence of note keys with each placement. The [edit](../../../rust/crates/blue-data/src/project/score/piano/editing.rs) appends a fresh note or detaches the original event, slot and key. Native callers can obtain the keys separately. XML and the WASM projection do not contain them.

The [native suite](../../../rust/crates/blue-data/tests/piano_roll.rs) passed 15 tests covering typed rejection, field order, defaults, overrides, identical notes, empty rolls, stale edits, exact replay and allocation on an undo branch. The [live TypeScript comparisons](../../../rust/parity/piano-roll27.mjs) use the original thirteen-degree roll and disposable field variants. They check the canonical XML, diagnostics, ordered notes, both CSD profiles and reload for each operation. Adding 10.00 at local beat 2 for one beat produced a single new event at 6.5 for 0.75 beats. Removing note 5 removed its 609.11118121882 Hz event with the overridden fields. Independent review also compared 140 successive add and remove operations against TypeScript and found a separate [discrete field issue](../project-xml/evidence.md#phase-29-discrete-piano-fields).

The focused run passed 12 XML and 12 CSD comparisons per target. In `pnpm rust:verify`, native Rust, Node WASM and Chromium WASM each passed 341 XML, 216 CSD, 69 timing, 202 playback and Blue Live pairs, 30 runtime pairs, 114 resources and 14 host CSD cases. All 26 JS tests passed, including pending compilation and stale edits. Both original and canonical inputs load on 134/134 paths (77/77 distinct). Generation without external hosts remains at 46 paths and 27 distinct projects. No baseline or example changed. See [desktop verification](../desktop-workbench/evidence.md#phase-29-piano-roll-note-creation-and-removal).

## Phase 30 piano roll group edits

Starting at `35af1ca5d`, the [group handler](../../../rust/crates/blue-data/src/project/score/piano/editing/groups.rs) validates the entire batch against one placement and revision. Move and trim store only changed positions or spans. Removal sorts the requested indices once, partitions in authored order and merges the same notes and keys on undo. [Native regressions](../../../rust/crates/blue-data/tests/piano_roll.rs) check complete payloads, keys, stale edits, atomic failures, no-ops and replay. Direct and nested wire records reject positional input. The [consumer tests](../../../rust/js/index.test.mjs) check whether writes invalidate queued compilation.

The [differential fixture](../../../rust/parity/piano-roll27.mjs) compares the full ordered XML, projections and realtime and disk CSD against live TypeScript. Notes 0 and 2 in the original first roll move one beat and degree, trim one beat from the left, then disappear. Each prefix ends in a separate canonical reload. A second sequence exercises distinct deltas, an unsorted removal, fields and a template override. Independent review caught missing original-example reloads and a permissive standalone record decoder. Both now have regressions.

All 20 native piano tests passed. The placed PianoRoll filter passed 16 XML and 16 CSD cases on each target. Full `pnpm rust:verify` passed on native Rust, Node WASM and Chromium WASM with 345 XML, 220 CSD, 69 timing, 202 playback and Blue Live, 30 runtime and 114 standalone cases each. The separate host suite covered 14 CSD cases per target. Example load and generation coverage did not expand. See [desktop verification](../desktop-workbench/evidence.md#phase-30-piano-roll-group-edits).

## Phase 31 piano roll clipboard

The [native clipboard](../../../rust/crates/blue-data/src/project/score/piano/editing/clipboard.rs) captures selection order, authored values and overrides at copy time, independently of note keys. Paste computes time from the earliest start and pitch from the first selected note. It applies source-degree intervals to destination pitches, using twelve degrees for MIDI. The [native tests](../../../rust/crates/blue-data/tests/piano_roll.rs) cover reversed field order, mixed scales, precision collapse, zero-length legacy notes, XML escapes, exact replay and key allocation after a branch.

Electron’s snapshot reads fields in their stored order and the add-many handler writes them in definition order. For reversed historical XML we map each value to its own definition before copying so gain and route cannot swap. Across tunings we keep the first note on the requested pitch even if the degree counts differ. A shorter payload fills trailing target defaults. Extra or out-of-range values fail the whole edit. Saving and checked reopening still validate the complete document.

Independent review identified two additional failure modes. The JS wrapper now rejects nonfinite numbers before JSON can turn them into inherited templates. A checked lower bound on the destination roll's XML node count rejects an oversized paste before expanding defaults or allocating identities. The 700-note, 501-field regression checks the next identity against an unedited control. The estimate is only a lower bound and does not reserve space for the rest of the project.

The [live differential](../../../rust/parity/piano-roll27.mjs) adds an original chord at beat 5 and a mixed-start phrase with fields and an override. It checks canonical XML, ordered projections, realtime and disk CSD and reload. Native checks also compare the generated clipboard operation and replay. All 27 focused native tests and 28 JS tests passed. The placed PianoRoll filter passed 18 XML and 18 CSD comparisons per target. Full `pnpm rust:verify` passed on native Rust, Node WASM and Chromium WASM with 347 XML, 222 CSD, 69 timing, 202 playback and Blue Live, 30 runtime and 114 standalone cases per target, plus 14 separate host CSD checks. All 134 paths (77 distinct projects) loaded and reloaded. Portable CSD without external hosts remains 46 paths (27 distinct projects). See [desktop evidence](../desktop-workbench/evidence.md#phase-31-piano-roll-clipboard).

## Phase 32 piano roll properties

At `d77102f0b`, a placed PianoRoll could be edited by note but the authored settings were not exposed as a document edit. The [properties operation](../../../rust/crates/blue-data/src/project/score/piano/editing/properties.rs) exchanges the instrument, template, scale base, pitch method and transposition in place. The inverse retains those five values. The operation does not replace notes, note keys, field values, scale ratios or sibling placements. The projection reports the scale name and the exact method alongside the MIDI flag.

The [document tests](../../../rust/crates/blue-data/tests/piano_roll.rs) verify one-step history, redo after unchanged or invalid input, exact state restoration, XML and reload, and disallow unknown wire fields. An explicit note template equal to a newly chosen roll template would reload as inherited. Reject the edit to keep the override distinguishable. Frequencies must be finite and positive. Pitch methods range from 0 to 2 and transposition must fit a signed 32-bit integer. A valid extreme transposition can still overflow a rendered frequency, which produces a compile diagnostic. [Named instrument substitution](../csd-generation/evidence.md#phase-32-named-piano-roll-instruments) has separate regression coverage.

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
- `rust/crates/blue-data/tests/piano_roll.rs` covers identity, validation, unchanged edits, history and save/reopen. `rust/parity/piano-roll-note-values35.mjs` compares mixed legacy field order, inherited and overridden templates, group values and rejected edits with live TypeScript. A follow-up for an empty legacy template passed all six focused XML and six CSD checks per target, including setup. The comparison treats empty template text as inherited. It does not normalize generated score text.
- `pnpm rust:verify` passed 54 piano roll tests and 367 XML and 242 CSD comparisons each on native Rust, Node WASM and Chromium WASM. The full example check still loads 134 paths (77 distinct originals). Host-free generation remains 46 paths (27 originals). Both locked inventories matched (34 portable, 871 desktop). Original changes under the existing license terms. No added dependencies, assets or notices.

## Phase 36 piano roll timing

- Typed snap and ruler operations validate enum strings and the complete named payload before swapping any values. The roll keeps its authored formats while following the project. The projection also resolves the primary and optional secondary format so native and JS editors agree when a project hides a locally enabled row. Disabling snap retains the step. Neither operation changes the project settings, note geometry, realtime CSD or disk CSD.
- `rust/crates/blue-data/tests/piano_roll.rs` covers all step and format names, legacy timing XML, invalid values, stale targets, replay, dirty state, placement keys, reload and siblings. `rust/parity/piano-roll-timing36.mjs` compares step changes, following the global ruler and restoring the local ruler against live TypeScript. The generated Node consumer checks cancellation on changed edits and continued compilation on unchanged and rejected operations.
- `pnpm rust:verify` passed 58 piano roll tests, 33 Node consumer tests and 370 XML and 245 CSD comparisons each for native Rust, Node WASM and Chromium WASM. All 134 paths (77 originals) loaded. Host-free CSD generation stayed at 46 paths (27 originals). Both Cargo inventories matched (34 portable, 871 desktop). No new assets, dependency changes or external code.

## Piano roll text preservation

- The Phase 36 follow-up distinguishes changing an existing field's settings from creating or renaming a field. Existing nonblank names containing tabs, line breaks or a historical reserved name can stay in place. Blank or XML-invalid names, duplicates, broken references and lossy numeric edits still fail. Independent review caught the blank-name exception. Rust's pre-existing reader can load an all-whitespace field name that TypeScript rejects. A changed definition cannot republish such a name. No reader or migration changes here.
- `rust/crates/blue-data/tests/piano_roll.rs` verifies the original name, field associations, value order, stable keys, dirty state and replay. `rust/parity/piano-roll27.mjs` compares loaded names, a trailing change in a tab-delimited note override and a shared template edit with live TypeScript. The Node consumer verifies cancellation on changed edits and no cancellation on rejected or unchanged requests.
- `pnpm rust:verify` passed 60 piano roll tests, 34 generated binding and consumer tests, and 373 XML and 248 CSD comparisons per target on native Rust, Node and Chromium WASM. All 134 paths (77 distinct originals) still load. Realtime and disk CSD generation without hosts still covers 46 paths (27 originals). No new dependencies, third-party code or assets. Portable and desktop inventories matched.

## Phase 41 arrangement operations

- The editing contract follows `packages/blue-app/src/shared/project-editor/patch-document.ts`, `packages/blue-data/src/arrangement.ts` and the numeric insertion rule from `packages/blue-app/src/shared/unified-library.ts` at `598dafeb1`. The TypeScript package is the live oracle. The model adds no XML fields. Add and Renumber sort the assignment and its existing opaque key together. Native history retains prior order even for unsorted imports. Paste uses a validated GenericInstrument snapshot including its opcodes and requires an available numeric slot. A copied assignment receives a new key.
- Editing supports a GenericInstrument body, comments, global orchestra and global score in one revision with title and score text. Old body-only wire patches retain their inverse shape. JS exposes detached targets, clipboard and authorable commands. Opaque structural history stays native. Script and BSB text is outside this Generic editor.
- New IDs must fit the supported numeric or ASCII named Csound grammar. Numeric aliases, conflicting helper names, invalid or ambiguous mixer links and unsafe Track or automation changes are rejected before publication. Unique source links follow a renumber while custom channel names remain in place. Renumber and Remove leave Piano Roll, tracker and authored score references unchanged, as in Electron. Check those references before playback. The supported ASCII ordering is deterministic and does not attempt locale-dependent collation of arbitrary imported labels.
- Adversarial review reproduced normalized mixer sentinels, empty legacy IDs, competing gate identities, enabling duplicate or invalid IDs, collisions with always-on and Blue Live helpers and JavaScript non-finite numbers becoming null. Fixed and independently rechecked. Regression checks cover these cases, independent pasted code, atomic text rejection, generated XML and CSD, savepoints, revision and key lifetime, undo branches and preserving a pending compilation on rejection. No physical UI or audible playback claim in this phase.
- The focused Orchestra run matched live TypeScript for 53 XML and 44 CSD cases on each of native Rust, Node WASM and Chromium WASM. Full `pnpm rust:verify` passed including 35 JS tests and the per-project generation manifest. All 134 paths (77 distinct projects) loaded before and after canonical reload. Host-free generation stayed at 46 paths (27 distinct projects). Passed 439 desktop tests, three ignored by default, the separate offline repeat/stop test, locked build and both Clippy modes, formatting, `pnpm test`, `pnpm lint` and whitespace checks. The 34 portable and 871 desktop Cargo license declarations matched. Original GPL-3.0-or-later changes using existing dependencies and notices.

## Phase 45 control edits

- `edit-bsb-performances` adds a detached per-assignment interface, typed performance writes and preset recall to the arrangement operation. The same document, revision and history boundaries apply on native Rust, WASM and the JS wrapper. The disposable builder is separate from the playing or saved project. Only a fully validated edit swaps into the assignment. The XML, replacement keys and automation identities remain owned by the portable model.
- [Control study](../../../rust/crates/blue-data/tests/bsb-controls.blue) and [integration tests](../../../rust/crates/blue-data/tests/bsb_performance.rs) cover nested gain and fixed parameter, continuous and stepped sliders, banks, XY, choices, text and file, line points, modified flag, grouped presets, revisions, rejection after a valid first member, undo and redo, canonical reopen and generation. Gain changes `gk_blue_auto0 init 0.25` to `0.5`. Snapshot2 of `blueLiveMidi.blue` sets cutoff to 1000 in TypeScript and Rust. [WASM edits](../../../rust/js/bsb.test.mjs) include stale revisions, malformed input, independent snapshots and invalidation of a pending compile only on publication.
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
