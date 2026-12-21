## 1. Implementation

- [x] 1.1 Support ordered chain editing, field validation and structural changes on eligible targets.
- [x] 1.2 Provide an Electron-style dialog with explicit Save and Cancel. Exercise cancellation, stale targets and reversible history.
- [x] 1.3 Verify generated notes, native and WASM operations and XML reload.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Review distribution scope and existing notices.
- [x] 2.3 Review — Resolve independent adversarial findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` with results and limitations.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots at both sizes, identifying any native UI outside renderer capture.
