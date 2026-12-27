## Implementation

- [x] 1.1 Audit the Track and Orchestra owner maps against the Electron workflow and original Rust generated numbers, and isolate any admission differences.
- [x] 1.2 Prove explicit Track identity and stable ownership for editable controls and Sends through XML reload, replacement, stale startup, Undo and unsupported cases. Cover grouped and older flat strips with independent outcomes.
- [x] 1.3 Measure supported shared playback in the silent engine, verify each source separately through live edits and record precise platform, launch and gesture boundaries.

## Delivery

- [x] 2.1 Checks — Run the focused behavior checks, `pnpm rust:verify`, `pnpm rust:ui:verify`, controlled silent audio, `pnpm test`, `pnpm lint`, `pnpm spec:check` and whitespace checks. Distinguish Linux, macOS and unavailable platforms.
- [x] 2.2 Licensing — Recheck scope, provenance and dependency impact.
- [x] 2.3 Review — Independently challenge ownership, restart, refusal, stale input and recovery. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/csd-generation/evidence.md`, the Mixer gesture matrix, roadmap and parity inventory.
