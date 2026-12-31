## Implementation

- [x] 1.1 Provide a reproducible capture command and guard against wrong output, duplicate or missing routes and dimensions.
- [x] 1.2 Check keyboard behavior, accessible names and geometry independently of image counts.
- [x] 1.3 Run the capture path, document inputs, negative checks, comparison and physical limitations.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Verify provenance and dependencies against the design.
- [x] 2.3 Review — Independently review the integrated change, including failure cases and the Node boundary. Resolve findings and repeat affected checks.
- [x] 2.4 Evidence — Record results and limitations in `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots at normal and constrained zoom.
