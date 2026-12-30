## 1. Field layout

- [x] 1.1 Align metadata and wrap multiline previews from the top while retaining the existing editors.
- [x] 1.2 Add wide and narrow rendered regressions for long values, first-line alignment and metadata geometry.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:test project_properties::tests`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Include multiline editing, validation, history and title caret reflow.
- [x] 2.2 Licensing — Confirm original desktop code with unchanged dependencies, notices and distribution inventories.
- [x] 2.3 Review — Obtain independent adversarial review of geometry, activation, draft ownership and test coverage. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Record results and remaining limits in `openspec/specs/desktop-workbench/evidence.md`, the parity inventory and the roadmap.
- [ ] 2.5 Visual — Compare matched Electron and GPUI screenshots for wide and narrow forms. Separate the Phase 91 baseline and automated layout measurements from unverified fresh captures.
