## 1. Transform Track selections

- [x] 1.1 Comparison owner — Inspect running Electron and its source, record revision, theme, platform, project, viewport, zoom, scale, controls, icons, geometry and interaction in design.md before implementation. Reproduce the missing clip commands and different Track-only reversal.
- [x] 1.2 Portable owner — Extend the existing blue-data selection planner and history under rust/crates/blue-data/src/project/score. Test all six transforms, unequal durations, authored units, ties, cross-row and interleaved targets, invalid bounds, identities, savepoint, branch, no-op, rejection and undo/redo.
- [x] 1.3 Parity owner — Exercise the named operation in rust/parity against live TypeScript on native Rust, Node WASM and Chromium. Check saved and reopened geometry and XML independently of source-derived expectations. Cover duplicate, mixed-surface, stale and invalid edits.
- [x] 1.4 Desktop owner — Extend apps/blue-gpui/src/workbench/timeline selection commands and tests. Verify selection and menu access from both types, focus, unavailable commands, Shift cancellation and stale replies, undo and redo. Revisit the Phase 251 composition recipe with a disposable Track.

## Delivery

- [x] 2.1 Checks — Run focused selection and desktop tests, `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm test`, `pnpm lint`, `pnpm spec:check` and `git diff --check`. Inspect untracked files.
- [x] 2.2 Licensing — Verify original changes, existing terms, distribution, notices and dependencies against the design.
- [x] 2.3 Review — Obtain independent adversarial review covering history, atomic failure, retained keys, diagnostics, stale callbacks, platform gaps, new Node requirements and expanded helper responsibilities. Resolve findings and rerun checks.
- [x] 2.4 Evidence — Update `openspec/specs/project-editing/evidence.md`, `openspec/specs/desktop-workbench/evidence.md`, openspec/electron-parity.md and openspec/roadmap.md with results and gaps. Run `pnpm spec:ready transform-track-selections` before archive.
- [x] 2.5 Visual — Compare matched Electron and GPUI captures from task 1.1, including constrained size, zoom, styles, action availability, selection and final positions. Record differences and outstanding checks.
