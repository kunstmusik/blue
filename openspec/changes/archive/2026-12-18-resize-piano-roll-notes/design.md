# Phase 28 design

## Context

Phase 27 at `403d05801` already resolves placed rolls, projects ordered notes, moves one note and owns history and playback invalidation. Use the [same example and test surfaces](../../../specs/project-editing/evidence.md#phase-27-piano-roll-note-movement). The [proposal](proposal.md) and the [document](specs/project-editing/spec.md) and [desktop](specs/desktop-workbench/spec.md) scenarios define scope.

## Goals / Non-Goals

Make one pair of local times reversible across native Rust, Node WASM and Chromium WASM. Keep the pointer, snapping and minimum drag width in GPUI. A placement key and revision-bound index suffice while note count and order are fixed. Leave structural note identity, library objects, instances, pattern sources and roll settings for later.

## Electron UI reference

Inspected the running macOS Electron editor before implementation. The reference at `403d05801` is unchanged from `7c919c0a2` under `packages/blue-app` and `packages/blue-data`. Start at `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/PianoRollEditor.tsx`. In its `pianoroll/` directory see `NoteCanvasMouseListener.ts` (hit testing, press, resize, release and cursor), `PianoRollCanvas.tsx` (paint and preview), and `types.ts` (snap). The time edit commits an update of the note pair. The separate resize helper's fixed minimum does not govern this gesture.

Open a disposable copy of `examples/soundObjects/pianoRoll.blue`. Select the six-beat placement starting at beat 5, the first in file order among three named PianoRoll. Expand Score Object Editor and scroll to 8.00 on the thirteen-degree scale. The dark capture used a 1200 × 800 window, 1200 × 768 content, 2× display, 100% app zoom, horizontal origin zero and vertical scroll 1470. Notes precedes Properties. Beneath them are Override, template, Snap: Beat, Ruler and Test. The 72 px pitch column meets a 20 px time bar. Beats are 64 px apart, rows 15 px tall, with degree 12 below 8.00 on alternating dark bands.

Measured in content coordinates at y = 650. Both edges reported `ew-resize`. The preview and released rectangles matched.

| Capture of note 8.00   | Pointer x | Local start, duration | Painted x, width | Generated start, duration |
| ---------------------- | --------- | --------------------- | ---------------- | ------------------------- |
| Right hover            | 325       | 0, 4                  | 72, 255          | 5, 3                      |
| Right drag and release | 325 → 261 | 0, 3                  | 72, 191          | 5, 2.25                   |
| Left drag and release  | 74 → 138  | 1, 2                  | 136, 127         | 5.75, 1.5                 |

In each capture the same note has y = 644.25 and height 13. The ordinary gray-500 fill and gray-600 border become white and gray-300 on selection. No visible grip, new icon, toolbar, tint or label appears. Use the existing palette, pitch highlight, ruler and Notes layout. GPUI retains the Phase 27 read-only template and snap summary since the other controls have no actions yet. Align the grid origin, pitch, scroll and zoom for comparison and record any dock or window differences.

## Decisions

### One edit for both edges

Extend `PianoRollEdit` in `rust/crates/blue-data/src/project/score/piano/editing.rs` with `ResizeNote { index: usize, start: f64, duration: f64 }`. A left trim changes both fields. Two commands would expose a partial edit and two undo steps. Keep the existing `PianoRollPatch` envelope (`document`, `revision`, `target`, `op`), named decoding and `applyPianoRoll` entry point. The first trim has this operation.

```json
{ "type": "resizeNote", "index": 0, "start": 0, "duration": 3 }
```

1. Resolve the document, current revision, placed roll and index before testing equality. An exact repeat is unchanged, including a loaded zero duration. Reject unknown fields, arrays, private restores and mixed move/resize payloads. Keep move behavior and diagnostics stable.
2. Validate the entire changed pair before writing. Start may be signed. Require finite start, duration and sum, positive duration and `start + duration > start` in machine precision. Use typed errors for time overflow and an invalid span, with a precise duration diagnostic for finite zero, negative or collapsed spans. Keep pitch, local grid and visual minima out of this validation.
3. Swap only timing through the existing private action and opaque inverse. Store the exact old values for native replay, including historical durations. The desktop's `ProjectHistory` owns the labeled undo and redo stacks and the saved state. Use `ProjectOperation::PianoRoll`, `ChangeKind::PianoRoll` and label “Resize Piano Roll Note”. Preserve authored order and placement identity through undo, redo and branching. Never rebuild an event from the lossy projection.
4. Extend the JS discriminated union in `rust/js/index.d.ts` and check the existing raw WASM and JS wrapper paths. Raw WASM returns a change flag. Preserve existing failure messages. The JS wrapper cancels pending compilation only when the flag is true. Neither path exposes a new inverse. Leave file publication and engine lifetime with the desktop owners.

### One hit test and one candidate calculation

Use `apps/blue-gpui/src/workbench/piano_roll/geometry.rs` for the cursor, press and drag calculations. Start inside `Space::visible_grid`. Retain GPUI's half-open rows so a boundary belongs only to the next row down. Electron's inclusive test allows both rows to claim it. Search reverse authored order. At 100%, the hit width is `w = max(4, duration × p)` where `p` is the authored `pixelSecond`. The painted width is `max(4, duration × p − 1)`. For the winning note, distance from either full hit endpoint strictly below `min(5, w / 3)` selects that edge. Only the visible part of a true edge zone is active. Clipping never moves a handle. At width 12, offsets 4 and 8 are body hits. Scale these pixel lengths once with `scale(rem)`.

Freeze the edge at press. Use the original start `S`, duration `D`, end `E = S + D`, minimum `m = 5 / p` and raw horizontal displacement `d = (pointerX − pressX) / (p × scale(rem))`. Preserve the grab offset. Recompute from this baseline on every preview and valid release. Do not accumulate deltas or reuse the body move's floor-at-press rule. Ignore pitch motion. With zero horizontal displacement return the exact original pair.

Use the projected local snap step `q`, independently of timeline snapping and visible grid line thinning. Skip the snap column when the step is absent or disabled. Let `R(v)` round `v / q` to nearest with half ties toward positive infinity, then multiply by `q`, as in Electron.

| Edge  | Clamp displacement                    | Apply snap to that displacement                               | Result (start, duration)                       |
| ----- | ------------------------------------- | ------------------------------------------------------------- | ---------------------------------------------- |
| Right | `t = max(d, −D + m)`                  | `u = R(E + t) − E`. Use `t = u + q` if `u < t`, else `t = u`. | `(S, max(m, D + t))`                           |
| Left  | `L = D − m`, `t = min(max(−S, d), L)` | `u = R(S + t) − S`. Use `t = u − q` if `u > L`, else `t = u`. | `A = max(0, S + t)`, then `(A, max(m, E − A))` |

Preserve Electron's operation order. On the right with `S = 0`, `D = 0.4`, `d = q = 0.1` and `p = 100`, floating subtraction makes the proposed adjustment just less than 0.1, so the end is approximately 0.6. A simple ceiling would give 0.5. Reject a nonfinite or unrepresentable result without publishing.

Apply these safeguards to avoid accidental edits observed in the Electron calculation. The width minimum governs changed drags only.

- A click, vertical motion alone or a return to press x always preserves the original timing, including off-grid notes.
- On the left, first return the original pair when `E < m`. There is no feasible nonnegative start. Otherwise clamp the final start to zero as a lower bound even after snapping. At 64 pixels per beat and beat snap, a one-pixel rightward drag from `(0.005, 0.073125)` has `E = m`. Rounding in `D − m` would step back a whole beat. Expect `(0, 0.078125)` with or without snap.
- If the left start lands back on `S` and `D ≥ m`, return the stored pair before deriving duration. The same gesture from `(1, 0.4)` would otherwise produce `0.3999999999999999` and consume redo.
- On the right, keep even a negative authored start. This edge can lengthen notes too short for a left drag.

### Gesture ownership and publication

Extend `workbench/piano_roll.rs` and its existing request with a body, left or right mode. A second independent handler would compete for capture. Keep one cached projection per revision, one candidate and one set of subscriptions. Paint via `piano_roll/drawing.rs` with both proposed times. Retain Phase 27's foreground preview and frozen scroll space so the dragged note stays visible over siblings and the grid stays still. Electron paints in index order and can expand its preview extent. Recompute extent on commit.

| Transition                   | Owner and checks                                                                                                                                                                                                                                                                                               |
| ---------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Idle → pressed               | Select the winning note on a plain left press. Require editable current binding and no pending draft for a gesture. Capture projection identity, document, target, revision, generation, index, measured space, viewport and focus. Keep body movement and empty-grid deselection.                             |
| Pressed → preview            | While the left button and guards hold, update only the local candidate and cursor. No model writes, compilation, history or playback. Keep the resize cursor for the captured edge.                                                                                                                            |
| Preview → released           | Recheck the original binding, selection, geometry, focus, active window and final visible-grid point. Emit at most one changed edit after a real drag. Drop pointer capture and the cursor override on all exits. A pending edit retains cancellation tracking until handled.                                  |
| Queued → applied or dropped  | In `workbench/score_panel.rs` check the live dock tree, editor generation, projection identity, selection, editability, focus, window activity, viewport, rem and space again before routing through the usual Workbench project command. Reject an intervening switch away and back. No deferred retargeting. |
| Any active state → cancelled | Consume Escape before transport. Discard on outside release, window exit, lost button, blur, deactivation, scroll, zoom, layout change, hidden pane, stale selection or binding, draft, save, undo, redo or replacement. Invalidate stale requests. An independent command still follows its normal rules.     |

Use the editor's cancellation generation through delivery. Keep the guards that invalidate it alive while the edit is pending, including blur, activation and pane changes. A lost and restored focus must still invalidate the request. Release the guards on cancellation, delivery or owner teardown. Check the live pane even before its activity notification arrives.

Electron can settle the last preview on release or history commands. Recompute at the actual release position and preserve the desktop cancellation policy to avoid applying a stale preview or taking the next undo step. Keep selection on the pressed index after local cancellation and through same-placement timing history. Clear it on inspection or document replacement. Refresh the projection and invalidate pending playback only on a durable change or history transition.

## Risks / Trade-offs

- A shared bug in both Rust paths could pass a round-trip check. Extend `rust/parity/piano-roll27.mjs` using the live setters in `packages/blue-data/src/sound-objects/piano-roll/piano-note.ts` and the roll in `packages/blue-data/src/sound-objects/piano-roll.ts`. Compare all three projections, diagnostics, canonical XML and full realtime and disk CSD before, after each edit and after reload. Retain only the existing parameter ID normalization. Preserve the original example hash and the generation manifest. The TypeScript reference has setters only. Skip invalid and stale edits there, compare with the last accepted snapshot and assert native errors and WASM messages independently. The harness reloads only its final snapshot. Add a first-trim-only case or reload isolated copies so both trims are verified without replacing the active document.
- The example scales eight local beats into six. In the captured trims other notes still end at 8. Live TypeScript confirmed exactly one replaced event per trim in each profile, retaining instrument 1 and trailing fields `261.62558 261.62558 80 0 1`. Assert that separately. For a separate edit of the original note to `(0, 12)`, the live reference retimes all 11 events in the roll in both profiles. The first duration becomes 6 and the sibling at frequency `784.87674` lasts 2 beats from beat 5. Canonical reload preserved both profiles. Give this case its own expectation for a change, independent of the harness's single-event `replaces` assertion.
- The public Rust enum gains a variant. Check every exhaustive match, including the desktop's currently irrefutable move binding and the native and browser test drivers. Preserve Phase 27 move, tuning and stale-request regressions.

## Implementation review

The gesture keeps its original edge and requires drag input before release. At fractional app zoom, the editor uses the exact zoom percentage and checks whether a snap boundary projects back to the same pointer coordinate. This prevents a full extra beat at exact boundaries without treating adjacent positions as ties. The editor keeps its cancellation guards through delivery. The workbench also checks visibility synchronously on a tab switch because a switch away and back can coalesce before repaint. See [desktop results](../../../specs/desktop-workbench/evidence.md#phase-28-piano-roll-note-resizing) and [portable results](../../../specs/project-editing/evidence.md#phase-28-piano-roll-note-resizing).

## Migration Plan

Ship the operation, declarations and consumers together. Roll back those changes together if necessary. Existing note fields store both times, so saved projects require no conversion and runtime keys stay out of XML.

## Constitution and license review

Original work in the existing GPL-3.0-or-later Rust, GPUI and parity scopes. Use Electron as a behavioral reference and the MIT Blue data package as a live reference. Preserve `rust/LICENSE-blue-data-MIT` and existing notices. Read the example in place and use disposable copies for save tests. No new dependencies, embedded material, assets or packaging changes. Recheck both locked inventories per [licensing guidance](../../../../LICENSING.md). No XML migration, new host access, foreign callbacks, embedded script execution or device audio.
