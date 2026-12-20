# Tasks

## 1. Portable point and range edits

- [ ] 1.1 Add typed Line operations and inverses beside the Phase 66 automation model under `rust/crates/blue-data/src/project/`. Reuse parameter resolution and bounds in `mixer/automation.rs` and `mixer/resolution.rs` and enforce stable source order, neighbor limits, protected first point and valid legacy coordinates.
- [ ] 1.2 Add pure one-line range preparation with one-sided anchors for time move and scale and bounded exact value shift. Verify LINEAR, STEP and EXPONENTIAL cases, equal-time ties, zero delta, an empty span, the step-1 anchor counterexample, and off-step fractional values including 0.19 with step 0.25. Assert authored preview, commit and reload agreement and atomic rejection when normalized anchors change the prior outside curve. Use live `@blue/data` and supported Java fixtures to check applicable behavior.
- [ ] 1.3 Expose checked requests through `rust/crates/blue-data-wasm` and `rust/js`. Cover native, Node and Chromium operation results, undo/redo, dirty state, save/reopen, branch preservation, CSD parity and invalidation. Use a deterministic host-free project for compiled and explicit replay evidence.

## 2. Single Line gestures

- [ ] 2.1 Refresh the Electron capture with the shaped tall line, active point and selected span before altering GPUI.
- [ ] 2.2 Connect the GPUI line surface to detached insert, move, delete and range gestures in `apps/blue-gpui/src/workbench/timeline/`. Reuse `drag.rs`, score beat/frame snap and the Phase 68 readout. Publish one semantic history entry on completion.
- [ ] 2.3 Verify active point identity, hover, exact snap, right-click first-point protection, final pointer revalidation and Escape before transport. Test active and idle focus in floating frames, resize, zoom, docking and focus cancellation, and failed draft settlement during save and undo. Check the 5-logical-pixel minimum on the unzoomed axis at 100% and 120%. Check that commit and history replay invalidate preparation and that cancel preserves the current run state.

## Delivery

- [ ] 3.1 Checks — Run focused native, JS and headless GPUI tests, `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [ ] 3.2 Licensing — Verify provenance of behavior references and any fixture. Preserve the affected Rust and GPUI scopes and review notices and inventories if distributed material changes.
- [ ] 3.3 Review — Obtain independent review of precision, XML, stale targets, rejection, draft and history transitions, and committed playback. Resolve findings and rerun affected checks.
- [ ] 3.4 Evidence — Update `openspec/specs/project-editing/evidence.md` and `openspec/specs/desktop-workbench/evidence.md` with visual, parity, history and explicit replay results and limits.
- [ ] 3.5 Visual — Compare matched Electron and GPUI screenshots of shaped lines, hover, active drag and single-line span in both baseline sizes and zooms, including a floating readout.
