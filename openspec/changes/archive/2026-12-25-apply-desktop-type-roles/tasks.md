## Implementation

- [x] 1.1 Add the seven role definitions and scaled helpers under apps/blue-gpui/src/style.
- [x] 1.2 Migrate app text, correct the Machine ruler and major titles, preserve authored BSB sizing.
- [x] 1.3 Add ordinary desktop tests for metrics and source regression cases.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Verify provenance and dependencies against the design.
- [x] 2.3 Review — Independently review the integrated change, including failure cases and the Node boundary. Resolve findings and repeat affected checks.
- [x] 2.4 Evidence — Record results and limitations in `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots at normal and constrained zoom.
