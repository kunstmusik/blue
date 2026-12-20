## 1. Implementation

- [x] 1.1 Capture the Electron behavior and visual reference for clip grid authoring.
- [x] 1.2 Create, update, reorder, duplicate and delete scenes. Edit launch defaults, toggle empty and Stop cells and create, rename, recolor, duplicate and clear clips. Edit GenericScore text. Preserve authored IDs on moves and undo, allocate fresh IDs for copies and validate occupancy before replacement.
- [x] 1.3 Use Track order and stable scene and bin identities, keep selection and drafts local and publish one command through ProjectHistory. Adding a Track uses the existing Score operation. Use Score editors and explicit transfers for other payload editing. Keep launching separate.
- [x] 1.4 Test native and WASM edits, rejected stale targets, history and reload.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Recheck license scope, provenance, dependencies and notices.
- [x] 2.3 Review — Request independent adversarial review, fix findings and rerun checks.
- [x] 2.4 Evidence — Record checks and limits in `openspec/specs/project-editing/evidence.md` and `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots at both sizes and record differences.
