## Implementation

- [x] 1.1 Separate the editor's running generator from its current publication ticket. Retain at most one waiting Test and validate its original context before starting it.
- [x] 1.2 Count actual launches under repeated Test and edit, late completion, cancellation, close, generator failure, retry and handoff to a different item with identical fields. Verify current draft, focus and dialog behavior.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:test library_score_test`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Verify original code, dependencies, notices and unchanged packaging against the design.
- [x] 2.3 Review — Obtain independent adversarial review of owner lifetime, delayed results, queued retries and dependency boundaries. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Record verified work counts, behavior and limits in `openspec/specs/desktop-workbench/evidence.md`. Run `pnpm spec:ready bound-library-score-tests` before archive.
