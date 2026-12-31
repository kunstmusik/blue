## 1. Implementation

- [x] 1.1 Add the FTable Converter and a guarded .csound7rc editor under Tools.
- [x] 1.2 Add a Code Repository Editor for the Electron SQLite tree. Protect the root and reject stale writes.
- [x] 1.3 Register the three project console panels and support explicit Java interpreter sessions where the configured runtime allows. Keep unavailable runtimes diagnosed.
- [x] 1.4 Exercise dismissal, stale file saves, malformed tables, repository persistence and interpreter isolation.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:ui:verify`, `pnpm rust:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Verify component terms and dependency scope.
- [x] 2.3 Review — Resolve independent review findings and retest affected paths.
- [x] 2.4 Evidence — Record results and limits in `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI renderer captures at both sizes and distinguish native UI.
