## Implementation

- [x] 1.1 Remove the four-effect restriction from qualifying processor lists. Use the logical and protocol limits for startup. Keep the physical bank, reservation, drain and compilation checks distinct for new installations.
- [x] 1.2 Verify 5 and 48 processors including a direct versus indexed stereo comparison, bypass and reorder. Test simultaneous additions beyond physical capacity, existing owners, reservations, refusal and recovery, and the effect to Send token boundary. Preserve stable identities, ordered rows, Undo and fallback.
- [x] 1.3 Verify rejection, recovery, operation history and stale ownership with focused tests.

## Delivery

- [x] 2.1 Checks — Run focused compiler, routing and host regressions, native and both WASM parity, locked desktop verification and guarded real-engine playback with no sound device. Run `pnpm spec:check`, lint and whitespace checks. Keep hardware and unrun checks visible.
- [x] 2.2 Licensing — Check existing scope, provenance and runtime dependencies.
- [x] 2.3 Review — Resolve independent review findings and repeat affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/host-execution/evidence.md`, the gesture matrix, roadmap and parity inventory.
