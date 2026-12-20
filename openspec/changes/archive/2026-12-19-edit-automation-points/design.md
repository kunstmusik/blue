# Design

## Context

Phase 66 supplies stable line targets and checked history submission. Phase 68 supplies mode, culling, point hit testing and readouts. Curves are canonical on owner parameters, with stored bounds, ordered points, curve type and exact decimal resolution. The UI projects the edited line in Score beats.

## Goals / Non-Goals

**Goals**

- Edit a selected line graphically with one reversible gesture and a recoverable cancel.
- Share model validation and math across native and WASM inputs and the GPUI preview.

**Non-Goals**

- Cross-row gestures belong to Phase 70. A numeric point editor, BPF import/export and Java-only shortcuts are outside this slice. Audible previews and active engine updates belong to the live phases.

## Electron UI reference

At `ac848de00`, see `packages/blue-app/src/renderer/components/workbench/panels/score/automation/AutomationLayerOverlay.tsx`, `packages/blue-app/src/renderer/components/workbench/panels/score/automation/AutomationLineView.tsx`, and `packages/blue-app/src/renderer/components/workbench/panels/score/automation/automation-line-utils.ts`. Model behavior is in `packages/blue-app/src/shared/project-editor/patch-score-automation.ts` and `packages/blue-app/src/shared/automation-range-math.ts`.

In a disposable `rust/fixtures/mixer-insert-study.blue` in the Root Score, the planning `assigned` and `small-single` views show the bright selected dB line and point on the Tone row. Both use the docked dark Blue theme on macOS 2×, at content areas 1200 × 768/100% and 900 × 650/120%. Source shows small dark-filled circles, a red hover outline, and a compact two-line beat/value annotation above the row clip. There are no additional toolbar controls. Pressing empty space inserts and immediately drags a point. Right-click removes a point after the first. Shift-drag selects a time span. Its interior moves, its edges scale, and Cmd/Ctrl-drag in its interior changes values. In the additional `point` and `point2` captures after a 116-pixel row-height drag, the red edge follows the pointer at beats 1.74 and 3.68 and the dark readout shows x above y with dB. The `single-range` state fills the included circles in green. Refresh the captures with tall rows, bent and equal-beat lines, hover, a range, drag and cancellation before implementation. Match the same viewport, theme, scale, zoom and host.

## Decisions

1. Resolve a document, revision, row and owner target against the selected line. Use checked indices within the captured ordered point list, with the insertion slot defined after existing equal-time points. Keep equal-time order and preserve untouched values and curve metadata. Clamp pointer candidates to neighboring times and bounds. The first point stays at beat zero for a new canonical line and cannot be deleted. Preserve a legacy first coordinate on unrelated edits. Use existing beat/frame time snap. Author values with exact nearest-step snapping from the parameter minimum followed by clamping, matching `automation-line-utils.ts:38–49`. This differs from the playback evaluator’s interpolation and quantization, and from XML load rules for absolute or legacy relative values. Preview and publish the same canonical value and prove that writer and loader preserve it. For minimum zero and step 0.25, input 0.19 becomes 0.25 in preview, history and reload. Public commands reject stale targets, nonfinite inputs or invalid point order before publication.
2. GPUI owns detached point and range previews and input capture. Take the candidate through the same pure preparation used by canonical submission. Recheck final pointer coordinates, document, revision, target, frame and captured geometry at release and commit at most one labeled entry. Escape precedes transport. Loss of pointer, host or focus, resize, zoom, docking, navigation, selection or competing publication cancels the draft. Save and undo pass through established draft settlement. On rejection leave the canonical line and any competing draft recoverable. Electron publishes point-gesture updates during drag. The GPUI preview remains detached for this offline slice, preserving the visible gesture and cancel behavior without intermediate document writes.
3. Share range preparation with the next phase. Prepare move and scale with one-sided boundary anchors. Publish only if the prior curve outside source and destination remains representable after canonical quantization and reload. An anchor changed by normalization or a changed outside evaluation rejects the whole candidate. For a step-1 linear line from (0, 0) to (4, 3), an anchor of 1 at beat 2 changes the evaluated value at beat 1.5 from 1 to 0. Reject that split. Verify representability from curve segments and normalization rather than accepting a visually close sample. Zero-delta and empty transforms leave history intact. Compare with live TypeScript for applicable LINEAR cases and Java Blue `3ca3f405` `ParameterLinePanel.java` and `Line.java` semantics for anchors, ties and first-point rules. Use the underlying curve at boundaries where the Electron helper interpolates linearly despite non-linear metadata.
4. Route changed parameter identities and the committed change kind to affected projections and playback invalidation. A completed edit or history replay requires fresh preparation before explicit playback. Cancel, rejection and no-op preserve dirty state and redo. There are no per-move engine writes.

## Risks / Trade-offs

Range scaling uses a minimum of 5 logical pixels on the unzoomed axis, converted through the captured geometry. Test at 100% and 120% app zoom. Using viewport indices for history would move the wrong member of an equal-time pair. Use source-order identity at the captured revision. Check legacy nonzero first times, one-point lines, linked manual-control locks, clip/row focus, and no-op drags. Keep the compilation fixture free of external script requirements.

## Constitution and license review

Portable code owns validation and publication, GPUI owns gestures, and the Player owns invalidation. Preserve .blue and public replay compatibility through named patches and opaque inverses. Implement original behavior in the existing GPL-3.0-or-later scopes. Electron, MIT @blue/data and Java source are behavioral references. Use existing licensed comparator fixtures. No dependency, copied source, asset, inventory or packaging change is planned.
