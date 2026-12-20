# Tasks

## 1. Curve display

- [ ] 1.1 Refresh the Electron baseline in all three modes with a shaped line and an edge readout before modifying GPUI. Reuse the selected-line and row-height states from Phase 67.
- [ ] 1.2 Add the mode control and a prepared curve overlay owned by `apps/blue-gpui/src/workbench/timeline.rs` and its timeline modules. Use committed line projections, shared row and beat geometry, and bounded path generation for continuous, stepped, quantized and equal-time cases.
- [ ] 1.3 Add Single Line hover, point hit mapping and the host-local beat/value readout. Verify culling, neighboring boundaries, cursor alignment, zoom, panel replacement and input ownership. Preserve Score bar interactions.
- [ ] 1.4 Extend `apps/blue-gpui/src/workbench/timeline/tests/redraw.rs` and focused geometry tests with deterministic per-update work counts. Compare unrelated edits, scrolling, resizing, mode changes and playhead ticks with a stationary viewport. Check rendered non-linear cases against the portable evaluator.

- [ ] 1.5 Exercise Score placement selection, keyboard Cut/Copy/Paste/Delete, context commands, background creation, and drags before switching, during both line modes, and after returning. Test idle and active input in the docked and floating Score, including a stale selected GenericScore, a replaced target, and Escape before transport.

## Delivery

- [ ] 2.1 Checks — Run `pnpm rust:ui:test`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [ ] 2.2 Licensing — Verify use of existing GPL-3.0-or-later scope, fixtures and drawing primitives. Compare notices and inventories if the integrated diff introduces a dependency or asset.
- [ ] 2.3 Review — Obtain independent review of clipping, hit mapping, notification dependencies, zoom and host overlay lifetime. Resolve findings and rerun affected checks.
- [ ] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` with the source revision, work counts, visual and interaction results, differences and limits.
- [ ] 2.5 Visual — Compare matched Electron and GPUI screenshots of mode, shape, point and edge-readout states, at both baseline sizes and zooms and in docked and floating panels.
