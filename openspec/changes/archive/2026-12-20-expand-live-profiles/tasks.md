## 1. Implementation

- [x] 1.1 Show the selected Track clip in the lower editor with a source waveform, authored timing and an explicit Preview action.
- [x] 1.2 Use the selected-only audition path for the authored excerpt, respecting source grants, timing, fades, cancellation and stale identities.
- [x] 1.3 Extend the prepared Track profile to bounded original-speed source excerpts with verified source and reader identity. Keep unsupported cases on the ordinary engine path.
- [x] 1.4 Verify preview isolation, source offsets, real audio output and safe fallback.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:ui:verify`, `pnpm rust:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Verify component terms and dependency scope.
- [x] 2.3 Review — Resolve independent review findings and retest affected paths.
- [x] 2.4 Evidence — Record results and limits in `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI renderer captures at both sizes and distinguish native UI.
