## 1. Verify stretch at tempo boundaries

- [x] 1.1 Compare Electron and Rust clock rules. Exercise both exact edges and small crossings on the same Sync and Re-Pitch project. Confirm prepared refusal before media access.
- [x] 1.2 Measure stereo onset, release, silence and pitch in each offline renderer after a step and a ramp. Retain Original-speed and fixed-clock scheduled controls.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:test --test all prepared_track_score::`, `node rust/parity/scheduled-media-audio.mjs` with absolute host and engine paths, focused prepared Track controls, scoped format and lint, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Confirm synthetic fixture provenance, dependencies, notices and packaging.
- [x] 2.3 Review — Independently challenge the clock math, both tempo refusals, stereo measurements and scheduler boundary. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Record observed frames, pitches, diagnostics and outstanding platform checks in `openspec/specs/host-execution/evidence.md`. Update the Electron parity inventory and roadmap.
