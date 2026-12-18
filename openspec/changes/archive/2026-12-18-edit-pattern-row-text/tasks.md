## 1. Implementation

- [x] 1.1 Model owner validates reversible row text and exact history in `rust/crates/blue-data`.
- [x] 1.2 Binding owner checks `rust/js` types, runtime and live `rust/parity` XML and CSD comparisons.
- [x] 1.3 View owner updates row and score inputs under `apps/blue-gpui/src/workbench/pattern_editor`.
- [x] 1.4 Session owner integrates field settlement, navigation, history, playback and tests in `apps/blue-gpui/src`.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:verify`, `pnpm rust:ui:test`, desktop format, Clippy and build, workspace tests, lint, OpenSpec and whitespace checks.
- [x] 2.2 Licensing — Check both locked inventories and the local package notices.
- [x] 2.3 Review — Independently review the integrated work, resolve findings and rerun affected tests.
- [x] 2.4 Evidence — Record outcomes, limits and comparison details in `openspec/specs/project-editing/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots at the same project state, viewport, scale and zoom.
