# Phase 48 tasks

## 1. Implementation

- [x] 1.1 Extend the portable BSB model in `project/bsb` with typed grid, nested creation, position, removal, stored dimensions and property edits. Protect identities, bindings, presets and automation.
- [x] 1.2 Integrate design edits into the arrangement history and expose detached grid state. Check commit, undo, redo, clean state, invalid input, no-op and canonical reopen.
- [x] 1.3 Extend `rust/js` and the differential tests with authorable wire commands and compare saved XML and generated CSD against the live model in native and WASM checks.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:verify`, `pnpm test`, `pnpm lint`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Recheck provenance, licenses and notices.
- [x] 2.3 Review — Independently review the integrated work, fix findings and rerun affected checks.
- [x] 2.4 Evidence — Record verification and limits in `openspec/specs/project-editing/evidence.md`.
