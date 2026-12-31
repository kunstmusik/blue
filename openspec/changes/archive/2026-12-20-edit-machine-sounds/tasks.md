## 1. Implementation

- [x] 1.1 Create and edit Machine output, score, instrument and comments, retaining inactive data.
- [x] 1.2 Edit private automation without changing a sibling or project mixer binding. Verify XML reload, generated output and reversible history on native and WASM.
- [x] 1.3 Exercise desktop selection, validation and cancellation and compare the editor with Electron.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Review distribution scope and existing notices.
- [x] 2.3 Review — Resolve independent adversarial findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` with results and limitations.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots at both sizes, identifying any native UI outside renderer capture.
