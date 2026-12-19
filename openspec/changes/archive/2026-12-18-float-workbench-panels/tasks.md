# Phase 39 tasks

## 1. Implementation

- [x] 1.1 Frame owner — Implement native lifetime, tab transfer and guarded returns in `workbench/frames.rs` and its modules.
- [x] 1.2 Editor owner — Resolve the live editor host for visibility, geometry and editing in `workbench/score_panel.rs` and associated views.
- [x] 1.3 Workbench owner — Add menu commands and focus routing, then test multi-window behavior, stale operations, shutdown, drafts and playback in `workbench/`.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:ui:test`, locked desktop format, Clippy, build, `pnpm spec:check` and `git diff --check`. Exercise native child windows and focus dispatch separately from the test platform.
- [x] 2.2 Licensing — Verify provenance, dependency scope and notices.
- [x] 2.3 Review — Independently challenge integrated focus, state, failure, stale callbacks and cancellation. Resolve findings and repeat affected checks.
- [x] 2.4 Evidence — Record checks and limitations in `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI captures including constrained geometry, check app zoom and document differences.
