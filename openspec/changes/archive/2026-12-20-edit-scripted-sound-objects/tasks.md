## 1. Implementation

- [x] 1.1 Add PythonObject and JavaScriptObject creation and expose all three script editors on selection.
- [x] 1.2 Preserve source and flags across undo, redo and XML reload, checking native and WASM patches.
- [x] 1.3 Exercise draft cancellation, save, stale target handling and the existing execution boundary.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Review distribution scope and existing notices.
- [x] 2.3 Review — Resolve independent adversarial findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` with results and limitations.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots at both sizes, identifying any native UI outside renderer capture.
