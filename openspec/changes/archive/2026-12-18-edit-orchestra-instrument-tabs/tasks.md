# Phase 42 tasks

## 1. Implementation

- [x] 1.1 Draft owner — Extend `apps/blue-gpui/src/project/draft.rs`, project session and history to retain the four editable instrument fields and protect hidden edits.
- [x] 1.2 View owner — Build the split Orchestra editor in `apps/blue-gpui/src/workbench/orchestra.rs` with the reference table, active tabs and inspection for embedded opcodes.
- [x] 1.3 Workbench owner — Integrate focus and detached frames, test selection, prompt cancellation, combined save and history, read-only and constrained cases in `workbench/orchestra_test.rs` and related tests.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:ui:test`, locked desktop format, Clippy, build, `pnpm spec:check` and `git diff --check`. Use disposable copies for edits. Check active-editor focus across frame changes and independent app zoom.
- [x] 2.2 Licensing — Verify provenance, dependency scope and notices.
- [x] 2.3 Review — Independently challenge integrated focus, state, failure, stale callbacks and cancellation. Resolve findings and repeat affected checks.
- [x] 2.4 Evidence — Record checks and limitations in `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI captures including constrained geometry, check app zoom and document differences.
