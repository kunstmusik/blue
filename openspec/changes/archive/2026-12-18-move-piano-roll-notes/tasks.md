## 1. Implementation

- [x] 1.1 Model owner adds placed piano roll projections, validated operations, history and portable tests under `rust/crates/blue-data`.
- [x] 1.2 Bindings owner extends WASM and JS APIs, tests and TypeScript comparisons in `rust/`.
- [x] 1.3 Editor owner implements scaled rendering and a cancellable note gesture under `apps/blue-gpui/src/workbench/piano_roll`.
- [x] 1.4 Session owner integrates current projections, inspector, panel, command lifecycle and headless GPUI tests in `apps/blue-gpui/src`.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:verify`, `pnpm rust:ui:test`, desktop format, Clippy and build, workspace tests, lint, OpenSpec and whitespace checks.
- [x] 2.2 Licensing — Check both locked inventories and the local package notices.
- [x] 2.3 Review — Independently review the integrated work, resolve findings and rerun affected tests.
- [x] 2.4 Evidence — Record outcomes, limits and comparison details in `openspec/specs/project-editing/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots at the same project state, viewport, scale and zoom.
