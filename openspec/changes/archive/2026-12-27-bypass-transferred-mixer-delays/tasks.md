## Implementation

- [x] 1.1 Trace the bypass token, dry/wet envelope and paused lifetime.
- [x] 1.2 Connect qualified projection, publication, command routing and history.
- [x] 1.3 Compare captured PCM to pause/resume behavior and test failed adoption.

## Delivery

- [x] 2.1 Checks — Run the focused Mixer cases, applicable silent audio checks, `pnpm rust:ui:verify`, `pnpm rust:verify`, `pnpm test`, `pnpm lint`, `pnpm spec:check` and git diff --check.
- [x] 2.2 Licensing — Check existing Blue assets and unchanged dependency, packaging and notice scope.
- [x] 2.3 Review — Independently challenge bypass, transition frames, refusal, owner reuse and history. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Record verified scope and limitations in `openspec/specs/csd-generation/evidence.md` and `openspec/specs/host-execution/evidence.md`, the roadmap, gesture matrix and parity inventory.
