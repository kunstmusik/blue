# Phase 37 tasks

## 1. Implementation

- [x] 1.1 Timeline owner — Measure render and observer counts in `workbench/timeline.rs` for unrelated notifications, playback, selection and drag.
- [x] 1.2 Panel owner — Implement registry, focus, availability, close, recovery and identity tests in `workbench.rs` and `workbench/{registry,locations}.rs`.
- [x] 1.3 Menu owner — Add Window groups and supported shortcuts in `menus.rs` and `main.rs`. Exercise nested menus, compact layouts and real dispatch from an editor.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:ui:test`, locked desktop format, Clippy, build, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Verify provenance, dependency scope and notices.
- [x] 2.3 Review — Independently challenge integrated focus, state, failure, stale callbacks and cancellation. Resolve findings and repeat affected checks.
- [x] 2.4 Evidence — Record checks and limitations in `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI captures including constrained geometry, check app zoom and document differences.
