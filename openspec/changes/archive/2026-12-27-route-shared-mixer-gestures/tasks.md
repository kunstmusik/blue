## Implementation

- [x] 1.1 Bind shared live state and queue to confirmed startup only.
- [x] 1.2 Check successful and refused edits, history, transport joins, and teardown.
- [x] 1.3 Measure the shared audio result with the real silent engine.

## Delivery

- [x] 2.1 Checks — Run the focused Mixer cases, applicable silent audio checks, `pnpm rust:ui:verify`, `pnpm rust:verify`, `pnpm test`, `pnpm lint`, `pnpm spec:check` and git diff --check.
- [x] 2.2 Licensing — Check existing Blue assets and unchanged dependency, packaging and notice scope.
- [x] 2.3 Review — Independently challenge startup races, ordinary fallback, failed routes, held notes and session ownership. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Record verified scope and limitations in `openspec/specs/desktop-workbench/evidence.md`, the roadmap, gesture matrix and parity inventory.
