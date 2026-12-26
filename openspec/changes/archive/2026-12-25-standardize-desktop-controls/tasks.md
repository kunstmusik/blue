## Implementation

- [x] 1.1 Map palette and active-tab states in style.rs. Align inputs and labels in control owners with role tests.
- [x] 1.2 Bound dock popups, improve keyboard splitter focus and check pressed metadata.
- [x] 1.3 Check constrained zoom, rendering and actions without replacing Kit focus or dispatch.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Verify provenance and dependencies against the design.
- [x] 2.3 Review — Independently review the integrated change, including failure cases and the Node boundary. Resolve findings and repeat affected checks.
- [x] 2.4 Evidence — Record results and limitations in `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots at normal and constrained zoom.
