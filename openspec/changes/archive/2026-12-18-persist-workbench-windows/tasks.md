# Phase 40 tasks

## 1. Implementation

- [x] 1.1 Storage owner — Implement bounded versioned preference I/O, shutdown and publication tests in `workbench/preferences/storage.rs`.
- [x] 1.2 Layout owner — Convert between Kit dock trees and checked stable data, retaining existing pane entities, in `workbench/preferences/tree.rs`.
- [x] 1.3 Frame owner — Reopen detached groups with safe window bounds in `workbench/frames.rs` and its modules.
- [x] 1.4 Workbench owner — Integrate startup, changes and reset, enforce validation and verify multiple frames across a restart in `workbench/preferences.rs` and tests.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:ui:test`, locked desktop format, Clippy, build, `pnpm spec:check` and `git diff --check`. Exercise a disposable preference directory through program restart, layout reset and damaged input. Review the app dependency inventory.
- [x] 2.2 Licensing — Verify provenance, dependency scope and notices.
- [x] 2.3 Review — Independently challenge integrated focus, state, failure, stale callbacks and cancellation. Resolve findings and repeat affected checks.
- [x] 2.4 Evidence — Record checks and limitations in `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI captures including constrained geometry, check app zoom and document differences.
