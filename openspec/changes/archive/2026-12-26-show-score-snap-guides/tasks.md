## 1. Show the active grid

- [x] 1.1 Comparison owner — Inspect the running Electron ScoreTimeCanvas and TempoLineView, theme and snap-grid-utils.ts, record the baseline in design.md before implementation and pin expected coordinates for fixed, triplet, AUTO, BAR, time, sample and FRAME cases.
- [x] 1.2 Timing owner — Share read-only resolution with rust/crates/blue-data/src/project/transport.rs and timing.rs. Test reference coordinates, 3/4 to 7/8, fractional frame ramps, disabled snap, extreme inputs and stable thinning at distant offsets without changing the native or JS gesture contract.
- [x] 1.3 Desktop owner — Integrate visible guides into apps/blue-gpui/src/workbench/timeline.rs and timeline/timing_rows/graph.rs. Check actual clipped coordinates, nested context, untouched Track and Pattern rows, click-through, zoom, scrolling, dense work counts, redraw and cancellation in timeline/tests.
- [x] 1.4 Workflow owner — Exercise the Phase 251 composition or its documented recipe with a real Score snap control, placement and tempo gesture, undo, redo, save and reopen. Verify unchanged unrelated timings, selection keys within the session and no history from presentation.

## Delivery

- [x] 2.1 Checks — Run focused timing and GPUI tests, `pnpm rust:ui:verify`, `pnpm rust:verify` for portable changes, `pnpm test` and `pnpm lint` for shared changes, `pnpm spec:check` and `git diff --check`. Inspect new files. Distinguish simulated tests from native checks by platform.
- [x] 2.2 Licensing — Verify original work and unchanged dependencies, notices and packaging against design.md.
- [x] 2.3 Review — Obtain independent adversarial review of coordinate stability, bounded work, input behavior, cancellation, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md`, openspec/electron-parity.md and openspec/roadmap.md with results and limitations. Run `pnpm spec:ready show-score-snap-guides` before archiving.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots at both sizes and zoom levels. Record actual platform, geometry, line density, control states, differences and open checks.
