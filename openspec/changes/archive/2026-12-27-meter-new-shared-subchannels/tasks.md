## Implementation

- [x] 1.1 Verify the shared layout and bind additional lanes at the confirmation boundary.
- [x] 1.2 Deliver shared readings and retire stale peaks through the existing meter pass.
- [x] 1.3 Test interleaving, stale generations, startup, teardown and real signal levels.

## Delivery

- [x] 2.1 Checks — Run the focused Mixer cases, applicable silent audio checks, `pnpm rust:ui:verify`, `pnpm rust:verify`, `pnpm test`, `pnpm lint`, `pnpm spec:check` and git diff --check.
- [x] 2.2 Licensing — Check existing Blue assets and unchanged dependency, packaging and notice scope.
- [x] 2.3 Review — Independently challenge stale frames, new owner reuse, stock meter preservation and replay. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Record verified scope and limitations in `openspec/specs/desktop-workbench/evidence.md` and `openspec/specs/host-execution/evidence.md`, the roadmap, gesture matrix and parity inventory.
