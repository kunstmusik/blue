## Implementation

- [x] 1.1 Audit local control outlines and add zoom regressions for Score and Blue Live chrome.
- [x] 1.2 Verify composited custom outlines and preserve quiet non-latching controls.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Record missing visual evidence.
- [x] 2.2 Licensing — Confirm unchanged provenance, dependencies and notices.
- [x] 2.3 Review — Resolve independent findings, check helper scope and rerun affected tests.
- [x] 2.4 Evidence — Record results and remaining limits in `openspec/specs/desktop-workbench/evidence.md`.

- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots of Score and Blue Live at 1200×768 at 100% and 900×650 at 120%. See the [matched 1× study and remaining limits](../../../../apps/blue/audit/control-boundaries.md).
