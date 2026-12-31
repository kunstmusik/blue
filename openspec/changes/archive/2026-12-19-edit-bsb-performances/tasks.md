# Phase 45 tasks

## 1. Implementation

- [x] 1.1 Expose a detached instrument interface with stable widget identifiers, authored geometry, font and color data, bindings, subchannels and preset paths. Keep the data usable by native Rust and JS.
- [x] 1.2 Submit typed control and preset edits through the revision-bound arrangement operation. Validate ambiguous targets, ranges, resolution, strings, compound values and automation before publication. Support parameter and selection restoration in one inverse.
- [x] 1.3 Test accepted, cancelled and rejected edits, real preset input, stale targets, dirty state, undo and redo, canonical reload and the next generated CSD. Exercise the wrapper and public types.

## Delivery

- [x] 2.1 Checks — Run focused native editing and JS wrapper tests, `pnpm rust:verify`, `pnpm test` and `pnpm lint`. Check desktop compilation and tests for shared operations. Run `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Verify provenance, dependencies and notices.
- [x] 2.3 Review — Independently review the integrated work, resolve findings and repeat affected checks.
- [x] 2.4 Evidence — Record results and limits in `openspec/specs/project-editing/evidence.md`.
