## Implementation

- [x] 1.1 Compare the fixed Rust graph with Electron and the existing native protocol. Specify profile boundaries and regression fixtures.
- [x] 1.2 Add independent route projection and ownership checks. Cover key preservation, reappearance, capacity, aliasing, mixed taps, disabled-edge feedback and failure without consumption.
- [x] 1.3 Emit dynamic traversal, retain startup gates and Master DSP and verify ordinary CSD separately.
- [x] 1.4 Validate host publication against Ready and confirmed ownership. Exercise refusal, stale identity and a real held stereo capture through addition, removal and restoration.

## Delivery

- [x] 2.1 Checks — Run focused routing tests, silent native captures, `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm test`, `pnpm lint`, `pnpm spec:check` and git diff --check.
- [x] 2.2 Licensing — Confirm existing Blue references, fixtures, deployment, dependencies and notices.
- [x] 2.3 Review — Independently challenge sparse slots, freshness, refusal, gate smoothing, stale responses, signal claims and dependency boundaries. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Record results and limitations in `openspec/specs/csd-generation/evidence.md`, `openspec/specs/host-execution/evidence.md`, the roadmap and parity and gesture inventories.
