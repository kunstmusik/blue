# Phase 43 tasks

## 1. Implementation

- [x] 1.1 Table owner — Implement Use, ID and name cells, commit and cancellation in `apps/blue-gpui/src/workbench/orchestra` and test rejected input.
- [x] 1.2 Commands owner — Add creation and context commands, independent copy and paste, focused shortcuts and binding to current operations in `workbench/orchestra.rs` and the owning workbench.
- [x] 1.3 Integration owner — Verify history, stale events, selected assignment, file reload, generated CSD and a real offline Blue Engine render for a new instrument.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:ui:test`, locked desktop format, Clippy, build, `pnpm spec:check` and `git diff --check`. Test slot availability against the existing Rust allocator and run `pnpm rust:verify`. Include a silent engine check for authored content and verify save and reload.
- [x] 2.2 Licensing — Verify provenance, dependency scope and notices.
- [x] 2.3 Review — Independently challenge integrated focus, state, failure, stale callbacks and cancellation. Resolve findings and repeat affected checks.
- [x] 2.4 Evidence — Record checks and limitations in `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI captures including constrained geometry, check app zoom and document differences.
