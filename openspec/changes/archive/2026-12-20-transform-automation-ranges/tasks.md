# Tasks

## 1. Joint range preparation and history

- [x] 1.1 Add stable clip keys and timing projection in the portable score node index and `rust/crates/blue-data/src/project/score/timeline.rs`. Preserve object-only legacy slots. Verify surviving clip keys and independent new object keys through interleaved Score object insert, duplicate, delete, paste, undo and redo, with keyed portable and JS access.
- [x] 1.2 Add typed atomic Multi Line editing under `rust/crates/blue-data/src/project/score/` using the Phase 69 range math and existing placement coordinate validators. Test both scale edges, an early selected item clamping a move, anchors at equal-time steps, partial scale overlap, the Phase 69 unrepresentable anchor with otherwise valid clips, and stale revision, row, line or placement before publication. Cover successful scaling of a simple clip and rejection of incompatible derived durations for original, sync and repitch in `audio_clip/settings.rs`.
- [x] 1.3 Expose the checked operation in `rust/crates/blue-data-wasm` and `rust/js`. Compare live TypeScript where applicable. Derive a clip–object–clip–object Track from `rust/fixtures/mixer-track-audio.blue` with generated test media, and use a nested repeated-name score for round-trip, compile, undo/redo, branch, dirty and explicit replay coverage.

## 2. Multi Line gestures

- [x] 2.1 Refresh the Electron baseline on a two-row project with a shaped line, an empty eligible row and linked clip placement before modifying GPUI.
- [x] 2.2 Add GPUI clip bars sufficient for Multi Line selection and previews. Implement marquee, Shift inclusion, move, edge scale, snap bypass and autoscroll in `apps/blue-gpui/src/workbench/timeline/` using shared frame and drag ownership.
- [x] 2.3 Verify active and idle selection in floating frames, preview and committed geometry, final pointer revalidation, one-entry undo/redo, Escape before transport, resize/zoom/docking/focus cancellation and recoverable pending drafts. Exercise owned autoscroll, stale autoscroll callbacks after cancellation, and the 5-logical-pixel minimum on the unzoomed axis at 100% and 120%. Ensure explicit replay uses newly prepared input after commit or history replay.

## Delivery

- [x] 3.1 Checks — Run focused native, JS and headless GPUI tests, `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 3.2 Licensing — Verify source and fixture provenance, GPL-3.0-or-later scope and generated audio handling. Review notices and inventories if the integrated diff changes distribution inputs.
- [x] 3.3 Review — Obtain independent review of atomic validation, range boundaries, authored timebase, clip interleaving, runtime keys, input handling and history. Resolve findings and rerun affected checks.
- [x] 3.4 Evidence — Update `openspec/specs/project-editing/evidence.md` and `openspec/specs/desktop-workbench/evidence.md` with baseline, parity, save/reopen, history, replay and known limits.
- [x] 3.5 Visual — Compare matched Electron and GPUI screenshots of range states at both baseline viewport sizes and zooms, with and without Shift, over a mixed Track and across rows, and with a floating Score host.
