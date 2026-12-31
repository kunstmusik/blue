## 1. Implementation

- [x] 1.1 Create each kind on eligible layers and test stable identity, order, undo, redo, save and reopen.
- [x] 1.2 Edit content and audio references through typed project operations. Verify native and WASM adapters and rejection cases.
- [x] 1.3 Match Electron controls and editor selection. Check save, cancel, failed edits and stale browse completions.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Review distribution scope and existing notices.
- [x] 2.3 Review — Resolve independent adversarial findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` with results and limitations.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots at both sizes, identifying any native UI outside renderer capture.
