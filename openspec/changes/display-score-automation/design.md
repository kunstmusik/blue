# Design

## Context

The keyed Score timeline projection in `rust/crates/blue-data/src/project/score/timeline.rs` and its GPUI Timeline consumer establish the current row and placement geometry. Phase 66 adds automation data and Phase 67 selects the authored display line. This change reads those values.

## Goals / Non-Goals

**Goals**

- Make assigned lines legible at the current scale in all three modes and keep Score mode usable for placement.
- Keep path and hit work tied to the visible range and the rows that changed.

**Non-Goals**

- Point and range operations belong to Phases 69–70. Transport and engine synchronization are independent.

## Electron UI reference

At `ac848de00`, see `packages/blue-app/src/renderer/components/workbench/panels/score/ScoreToolbar.tsx` and `packages/blue-app/src/renderer/components/workbench/panels/score/automation/AutomationLineView.tsx`. `packages/blue-app/src/renderer/components/workbench/panels/score/layer-groups/ScoreTimeCanvas.tsx` and `packages/blue-app/src/renderer/components/workbench/panels/score/layer-groups/TrackLayerGroupCanvas.tsx` place the overlays on existing rows.

Planning captures used a disposable `rust/fixtures/mixer-insert-study.blue` in the docked Root Score, dark Blue theme, macOS 2×, at 1200 × 768 content and 100% zoom and 900 × 650 and 120%. The left toolbar orders Score, Single Line, Multi Line, then Root. Filled blue emphasis identifies the current mode. Snap, Ruler and the gear stay right aligned. In `assigned` and `small-single`, a bright green dB line begins inside the short Tone row and extends horizontally. The `multi` and `small-multi` states show a dimmer green line and visible point circle at the same row and beat. Source confirms dim lines without point handles in Score mode and a bright selected line with handles in Single Line. Readout is two compact near-point x/y lines with a unit when present. It escapes the row clip and flips at the window edge. The additional `tall`, `point` and `point2` states show the shaped line clear of the row controls, with a dark monospaced readout anchored to a red-outlined point and followed by the dB unit. Refresh before implementation with normal and tall rows, scrolling, point hover near both edges and a floating Score panel.

## Decisions

1. Timeline owns mode, hover and hit state per view. Its committed row projection carries line identity, selection, range, color and ordered points. Keep geometry with existing timeline beat and row transforms. Dim passive lines, draw active handles above them, leave placement input with existing score handlers in Score mode and clear automation hover on mode or target loss.
2. Limit segment and handle work to visible rows and beat bounds, retaining the bordering points necessary for interpolation and equal-beat transitions. Map hit results to their original line points after culling. Reuse the portable evaluator for curved and quantized paths where needed so geometry follows the authored playback curve. Electron draws an unquantized polyline even when authored curve metadata would evaluate differently. Accurate STEP and EXPONENTIAL rendering is a deliberate difference, covered against authored values. Bound path construction by display work rather than quantizer step count.
3. Keep the annotation in the current GPUI host overlay, outside row clipping and within usable window bounds. It reads from committed line state until Phase 69 supplies a gesture preview. Use explicit row, layout, mode and viewport invalidation. Unrelated project updates or playhead ticks with unchanged viewport cause no curve rebuild.

4. Gate placement command dispatch and gesture starts centrally on Score mode, including `timeline/selection.rs` keyboard and clipboard entry points, object and background context menus, background creation, and placement drag and resize. Suspend placement selection and paste targets while a line mode owns input. On return to Score, revalidate any retained selection and paste target against current document and visible path. Keep child text editor input local. Escape in an active automation gesture is consumed before transport, including in a floating frame.

## Risks / Trade-offs

Culling can drop one side of an equal-time transition or misidentify a surviving handle. Compare viewport output with the corresponding full projection, including first and last segments. Validate work counts for a large line using unrelated notifications, horizontal scroll and row resize.

## Constitution and license review

This is a read-only projection of the canonical model. Mode, hover and geometry are local to Timeline. Use original code in the existing GPL-3.0-or-later GPUI scope, existing drawing primitives and checked-in fixtures. The Electron sources and captures establish behavior and appearance. No cross-scope material, new library, asset, notice inventory or packaging change is planned.
