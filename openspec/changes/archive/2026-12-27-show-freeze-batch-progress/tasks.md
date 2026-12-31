## 1. Freeze batch progress

- [x] 1.1 Capture the Electron baseline, check the Phase 146 fixture, selection and existing worker and publication ownership.
- [x] 1.2 Report named ordered rows, active progress, staged versus committed work and terminal states. Keep ordinary exports independent.
- [x] 1.3 Exercise duplicate labels, mixed actions, clock reset, cancellation during work and after staging, disabled repeated cancellation, dismissal, conflicts, retained media and one-step undo with disposable fixtures.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:test freeze_progress`, offline and managed silent cases, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Check original work, unchanged dependencies, notices and packaging.
- [x] 2.3 Review — Independently challenge cancellation, stale state, history, file ownership and responsive layout. Resolve findings and rerun affected tests.
- [x] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` and the Electron parity inventory with checks and remaining limits.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots at normal and constrained sizes and document intentional differences.
