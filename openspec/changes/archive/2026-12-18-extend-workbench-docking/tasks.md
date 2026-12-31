# Phase 38 tasks

## 1. Implementation

- [x] 1.1 Movement owner — Implement edge targets, tab and group moves, stale drag checks and tests in `workbench/movement.rs`.
- [x] 1.2 Rail owner — Render scalable edge rails and slideout controls in `workbench/rail.rs` and exercise pointer interaction.
- [x] 1.3 Workbench owner — Wire slideout lifetimes, sizes, menus, focus and group zoom in `workbench.rs` and scoped modules. Test pinned, minimized, hidden, zoomed and constrained states.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:ui:test`, locked desktop format, Clippy, build, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Verify provenance, dependency scope and notices.
- [x] 2.3 Review — Independently challenge integrated focus, state, failure, stale callbacks and cancellation. Resolve findings and repeat affected checks.
- [x] 2.4 Evidence — Record checks and limitations in `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI captures including constrained geometry, check app zoom and document differences.
