## 1. Reference

- [x] 1.1 Capture Electron with a pending GenericScore edit. Trace the session and pending patch arguments through the actual Test handler and record any difference in design.md.

## 2. Implement and verify

- [x] 2.1 Add the scoped Test action and isolated generation in library_item. Reuse score_preview and verify pending source, timing, validation failure, focus restoration and unchanged project, playback and SQLite state.
- [x] 2.2 Exercise deterministic cancellation, edits, IME, changed tabs and same-name item replacement. Check stale success and failure, busy publication and prompt guards. Recheck ordinary Score Test.

## Delivery

- [x] 3.1 Checks — Run focused `pnpm rust:ui:test library_score_test` and Score preview checks, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Inspect new files and exercise the visible workflow.
- [x] 3.2 Licensing — Verify original work, notices and unchanged dependency and packaging scope.
- [x] 3.3 Review — Independently challenge draft freshness, delayed replies, focus, cancellation, execution isolation and dependency boundaries. Resolve findings and rerun affected checks.
- [x] 3.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md`, openspec/electron-parity.md and openspec/roadmap.md. Distinguish generated text, simulated interaction and actual UI checks. Record gaps.
- [x] 3.5 Visual — Compare matched Electron and GPUI screenshots at normal and constrained sizes. Check Test placement, typography, focus, busy state, result or error, zoom and theme. Record intentional differences and platform gaps.
