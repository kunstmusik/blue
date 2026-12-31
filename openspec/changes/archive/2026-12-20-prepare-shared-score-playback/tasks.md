## 1. Implementation

- [x] 1.1 Compare Electron selection rules and native engine requirements.
- [x] 1.2 Prepare track-free Csound Score playback using the stock shared capability. Preserve authored Score statements, negotiate readiness and verify parked, playing, paused and completed states with one session owner.
- [x] 1.3 Verify real engine playback, fallback and teardown on supported inputs.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Recheck license scope, provenance, dependencies and notices.
- [x] 2.3 Review — Request independent adversarial review, fix findings and rerun checks.
- [x] 2.4 Evidence — Record checks and limits in `openspec/specs/csd-generation/evidence.md`.
- [x] 2.5 Runtime — Check pause, resume, stop, replay and device ownership with the stock engine.
