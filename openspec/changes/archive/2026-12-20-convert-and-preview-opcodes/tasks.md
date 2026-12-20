## 1. Implementation

- [x] 1.1 Add typed conversion and source preview in rust/crates/blue-data and exercise both styles, rejection and replay.
- [x] 1.2 Expose the operation and formatter on WASM and JS and compare XML, CSD and source against live TypeScript.
- [x] 1.3 Wire the style menu and preview in apps/blue-gpui/src/workbench/opcodes. Verify selection, focus, pending drafts and history.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm test` and `pnpm lint`. Run `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Recheck scope, dependencies, assets and notices.
- [x] 2.3 Review — Independently challenge the implementation and resolve findings before commit.
- [x] 2.4 Evidence — Record results and limits in `openspec/specs/project-editing/evidence.md` and `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots of the form and source dialog at both zoom levels.
