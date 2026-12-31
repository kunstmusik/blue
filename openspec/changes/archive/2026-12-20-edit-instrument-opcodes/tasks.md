## 1. Implementation

- [x] 1.1 Implement instrument ownership, typed edits and replay in rust/crates/blue-data. Verify copying, aliasing, rejection, XML and CSD.
- [x] 1.2 Check native, JS and WASM bindings against the TypeScript reference under rust/parity.
- [x] 1.3 Integrate apps/blue-gpui/src/workbench/orchestra and the UDO editor, including selection, history, save, floating frames and a caller render.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm test` and `pnpm lint`. Run `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Recheck scope, dependencies, assets and notices.
- [x] 2.3 Review — Independently challenge the implementation and resolve findings before commit.
- [x] 2.4 Evidence — Record results and limits in `openspec/specs/project-editing/evidence.md` and `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots for both instrument types at both zoom levels.
