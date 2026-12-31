## 1. Implementation

- [x] 1.1 Offer disk CSD export and WAV rendering. Verify no-clobber, close and cancellation.
- [x] 1.2 Check cumulative authoring, undo, reload and playback. Measure real disk audio against expected notes, duration, channel count and silence.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Review distribution scope and existing notices.
- [x] 2.3 Review — Resolve independent adversarial findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` with results and limitations.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots at both sizes, identifying any native UI outside renderer capture.
