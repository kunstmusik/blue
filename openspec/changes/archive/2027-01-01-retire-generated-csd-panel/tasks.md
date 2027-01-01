## 1. Desktop

- [x] 1.1 Retire the generated panel, command and editor refresh. Keep modal inspections, diagnostics, playback and standalone editing.
- [x] 1.2 Restore existing layouts and verify read-only defaults, focus and reset.
- [x] 1.3 Update guidance and opt-in comparison coverage for the remaining edit path.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:verify`, the performance parser tests and `pnpm spec:check`.
- [x] 2.2 Licensing — Confirm no license, asset or inventory changes.
- [x] 2.3 Review — Independently review the integrated change including layout fallback, failures and Node helper boundaries, resolve issues and rerun affected checks.
- [x] 2.4 Evidence — Record results and limits in `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched screenshots of Electron and GPUI using the Phase 130 dialog evidence and verify the updated read-only layout on macOS.
