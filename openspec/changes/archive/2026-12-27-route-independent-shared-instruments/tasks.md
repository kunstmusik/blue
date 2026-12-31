## Implementation

- [x] 1.1 Check current shared filters against the Electron source and verify naming, ordering, sparse assignments, missing or competing owners, stale changes and unsupported writers.
- [x] 1.2 Retain the terminal Mixer and compare ordinary and shared startup controls, independent levels and gates, with and without a saved Send layout. Keep one-source regression checks.
- [x] 1.3 Exercise two voices through the shared desktop and silent engine. Measure per-voice signal, no retriggers, control preview and cancellation, history, transport and failure. Document which Score-first and Clips-first interactions were exercised.

## Delivery

- [x] 2.1 Checks — Run the focused behavior checks, `pnpm rust:verify`, `pnpm rust:ui:verify`, controlled silent audio, `pnpm test`, `pnpm lint`, `pnpm spec:check` and whitespace checks. Distinguish Linux, macOS and unavailable platforms.
- [x] 2.2 Licensing — Recheck scope, provenance and dependency impact.
- [x] 2.3 Review — Independently challenge ownership, restart, refusal, stale input and recovery. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/csd-generation/evidence.md`, the Mixer gesture matrix, roadmap and parity inventory.
