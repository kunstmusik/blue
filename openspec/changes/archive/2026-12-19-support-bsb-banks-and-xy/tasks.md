# Phase 44 tasks

## 1. Implementation

- [x] 1.1 Implement typed horizontal and vertical bank and XY loading and canonical writing in the shared widget model, including legacy value conversion and identity checks.
- [x] 1.2 Expand each binding in CSD and synchronize parameter values using the existing resolution and automation contracts.
- [x] 1.3 Compare live TypeScript project and standalone cases, malformed shapes and generated code across native and WASM.

## Delivery

- [x] 2.1 Checks — Run the focused widget comparisons, `pnpm rust:verify`, `pnpm test` and `pnpm lint`. Run `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Verify provenance, dependencies and notices.
- [x] 2.3 Review — Independently review the integrated work, resolve findings and repeat affected checks.
- [x] 2.4 Evidence — Record results and limits in `openspec/specs/project-xml/evidence.md` and `openspec/specs/csd-generation/evidence.md`.
