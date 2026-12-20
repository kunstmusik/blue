## 1. Implementation

- [x] 1.1 Check Electron reader and time conversion semantics.
- [x] 1.2 Implement guarded playback and native and WASM regression coverage.
- [x] 1.3 Verify short audio across wraps, nonzero start and release, including linked mute and solo behavior.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Recheck license scope, provenance, dependencies and notices.
- [x] 2.3 Review — Request independent adversarial review, fix findings and rerun checks.
- [x] 2.4 Evidence — Record checks and limits in `openspec/specs/csd-generation/evidence.md`.
- [x] 2.5 Runtime — Check real looping and non-looping playback against the Phase 72 reference.
