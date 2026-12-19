# Phase 54 tasks

## 1. Implementation

- [x] 1.1 Expose an effect snapshot and a revision-bound edit by entry ID in `project/mixer`. Reuse typed BSB operations and the existing design checks. Validate draft text, style and port counts. Preserve UDOs, automation and bypass state.
- [x] 1.2 Provide the Rust and WASM project API and history adapter. Verify identity after moves, stale rejection, independent effects, atomic failure, no-op and save, undo and redo.
- [x] 1.3 Compare canonical XML and generated sound code for a real knob and definition with TypeScript on native and both WASM targets. Measure offline gain before and after the edit with blue-engine.

## Delivery

- [x] 2.1 Checks — Run focused Rust tests, `pnpm rust:verify`, `pnpm test`, `pnpm lint` and the locked desktop checks. Run `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Verify source and notice boundaries.
- [x] 2.3 Review — Adversarially review the integrated work, resolve findings and repeat affected checks.
- [x] 2.4 Evidence — Record checks and limits in `openspec/specs/project-editing/evidence.md`.
