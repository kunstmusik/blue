## 1. Selection

- [x] 1.1 Apply Cobalt and white to selected field, editor and Output text. Preserve non-text selection and clipboard behavior.
- [x] 1.2 Verify contrast, selection changes, source and Output. Exercise Default Author in the paired audit.
- [ ] 1.3 Cover the remaining two-window case. Create a field in a surviving window during the same GPUI update that closes another window. Ensure the selected text gets white ink and editor focus still triggers opcode lookup.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Confirm dependencies and notices remain unchanged.
- [x] 2.3 Review — Independently review integrated changes, resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` with coverage and limitations.
- [x] 2.5 Visual — Compare matched GPUI and historical renderer Project Defaults captures.
