## 1. Implementation

- [x] 1.1 Model owner adds validated commands, private inverses, positional changes and tests in `rust/crates/blue-data`.
- [x] 1.2 Bindings owner updates declarations, JS tests and the TypeScript differential exercise in `rust/parity`.
- [x] 1.3 Editor owner adds compact numeric inputs and the row controls under `apps/blue-gpui/src/workbench/pattern_editor`.
- [x] 1.4 Session owner handles revision-scoped row changes, command publication and full editor tests in `apps/blue-gpui/src`.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:verify`, `pnpm rust:ui:test`, desktop format, Clippy and build, workspace tests, lint, OpenSpec and whitespace checks.
- [x] 2.2 Licensing — Check both locked inventories and the local package notices.
- [x] 2.3 Review — Independently review the integrated work, resolve findings and rerun affected tests.
- [x] 2.4 Evidence — Record outcomes, limits and comparison details in `openspec/specs/project-editing/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots at the same project state, viewport, scale and zoom.
