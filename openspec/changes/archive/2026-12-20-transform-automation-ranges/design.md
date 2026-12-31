# Design

## Context

Phase 69 establishes canonical single-line range math and held gesture previews. Current GPUI Score shows clip counts, while `rust/crates/blue-data/src/project/score.rs` retains ordered mixes of audio clips and SoundObjects. The keyed model and UI need addressable clip geometry to support joint transforms.

## Goals / Non-Goals

**Goals**

- Match visible cross-row selection, move and scale and their Shift inclusion rule.
- Validate and publish curves and placements together, with exact identity and native timebase restoration.

**Non-Goals**

- The Java-only automation range clipboard is a separate feature. Existing Score copy and paste retain their current scope. Live reconciliation and score scheduling have their own changes.

## Electron UI reference

At `ac848de00`, see `packages/blue-app/src/renderer/components/workbench/panels/score/automation/MultiLineOverlay.tsx`, `packages/blue-app/src/renderer/components/workbench/panels/score/LayerPanel.tsx`, and `packages/blue-app/src/shared/project-editor/patch-score-automation.ts`. Both current Score canvases draw row-local curves and participating item previews. Java Blue `3ca3f405` `MultiLineMoveMouseListener.java` and `MultiLineScaleMouseListener.java` establish the historical boundary and object rules. Current Electron supports range move and scale. Java Copy, Cut, Paste and Remove actions in Multi Line are historical extension references.

The planning `multi` and `small-multi` captures use a disposable `rust/fixtures/mixer-insert-study.blue`, docked Root Score, dark Blue theme, macOS 2×, 1200 × 768 at 100% and 900 × 650 at 120%. Multi Line appears highlighted in the three-part Score toolbar, the green dB curve is dimmed, and the compact row keeps the A control. The additional `multi-range` state and its 120% counterpart show a blue outline around a translucent dark-blue rectangle across the selected row, with the dimmed curve and bar still visible beneath it. Source gives its interior and edges move and resize cursors. There are no separate toolbar buttons. Refresh the running baseline with two assigned rows, an empty eligible row, a Shift-selected placement and audio clip, and drag at a viewport edge. Capture the same ordered mixed Track after the GPUI change at both sizes and zooms and in a floating frame.

## Decisions

1. Give AudioClip a stable document-local identity through the score node index and expose keyed clip bars sufficient for selection and preview. Resolve through the mixed Track's ordered slots, where a clip is stored by the count of preceding SoundObjects. In-row time changes preserve child order, existing media identity and clip source and fade fields. Derive clip geometry using the same row projection as SoundObjects. Keep IDs out of .blue. Expose keyed access through portable and WASM/JS projections and preserve stable object-only slots for legacy callers. Check survivor keys across insert, duplicate, delete, paste and undo in an interleaved Track. A simple authored duration can scale if valid. For `audioTiming` original, sync and repitch, validate the requested duration against its derived timing in `project/audio_clip/settings.rs` and reject a mismatch without rewriting source bounds, timing mode or media.
2. Capture the document, revision, visible score path, rows, line ownership, range endpoints and any explicit Shift-selected placements on gesture start. Include eligible rows without lines. Shift selects items with positive interval intersection during marquee creation. Capture the resulting set by durable runtime identity. Plain marquee is automation-only. Each move uses a common delta, clamped so the range and earliest selected item stay at nonnegative beats. Scale around the opposite edge and update each included placement's start and end, deriving duration in its original timebase. Reject partial overlap before preparing either curves or placements.
3. Use Phase 69's one-sided line anchors in a shared pure preparation for preview and submission. Keep timing and membership checks together. Reject nonfinite geometry, stale or duplicate targets, ineligible placements, or any anchor that changes the prior outside curve after canonical normalization and reload. An unrepresentable anchor on one target aborts the whole curve and placement operation. In mixed and nested timelines, test displayed beat coordinates, authored local coordinates and tempo conversion explicitly. Use one typed operation and inverse with the affected prior values and exact runtime identities. Preserve the selection after a successful move or scale at its new bounds.
4. Timeline owns the marquee and detached preview. Use horizontal snap and Cmd/Ctrl bypass. Resolve the 5-logical-pixel minimum on the unzoomed axis through the captured geometry at either app zoom. Gesture-owned autoscroll may update the viewport offset and reproject the pointer. Resize, zoom, docking, focus loss, mode or score-path changes, and competing geometry changes cancel the preview and revoke queued autoscroll. Escape precedes transport. Release revalidates the final pointer, candidate, frame, geometry, target and revision before publishing once. Rejected commands leave existing drafts recoverable. A committed edit or history replay invalidates affected playback preparation for explicit replay. Live rescheduling belongs to its own phase.

## Risks / Trade-offs

A marquee can intersect long items starting before its left edge. Test clamped moves and refusal to scale such items. Also check interval-edge-only contact, discontinuous boundary points, equal row labels, mixed-track interleaving and a failed clip validation alongside a valid curve. Avoid replacing the whole project or prolonging draft ownership during asynchronous work.

## Constitution and license review

The document owns stable targets and atomic publication, the desktop owns transient geometry and gestures, and the host owns playback. Preserve .blue forms and native/WASM operation parity. Implement original behavior within GPL-3.0-or-later code. Electron, MIT @blue/data and Java are behavioral references. The existing mixed Track test project uses generated test WAVs resolved in a disposable directory. No copied asset, dependency, inventory or packaging change is planned.
