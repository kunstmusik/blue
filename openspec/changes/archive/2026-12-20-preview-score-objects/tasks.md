## 1. Implementation

- [x] 1.1 Add a read-only Generated Score preview for GenericScore, PianoRoll and PatternObject with focused generation and selection tests.
- [x] 1.2 Implement and verify independent Piano Roll audition and release across lifecycle changes.
- [x] 1.3 Match local Piano Roll zoom shortcuts and directional bounds. Verify serialization, history, focused dispatch and app zoom independence.

- [x] 1.4 Audition a selected Score subset through the existing Player and check isolated null PCM, cancellation and unchanged history.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Review distribution scope and existing notices.
- [x] 2.3 Review — Resolve independent adversarial findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` with results and limitations.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots at both sizes, identifying any native UI outside renderer capture.
