## Implementation

- [ ] 1.1 Use a single indexed Opcode array for qualified enabled startup effects, including delays, constant stereo transforms and bound gains. Initialize each enabled owner once. Resolve performance by the validated startup token from the ordered entry stream for Master Post and supported routed Pre and Post taps.
- [ ] 1.2 Keep authored identity, startup token, native site, order, gate and reusable physical position distinct. Guard disabled holes, Sends, empty entries and cold replacements. Share the ordered dispatch logic, retain the reusable instrument path for additions, and keep Master last. Verify clean start, moves, bypass and memory across Undo with real stereo captures.
- [ ] 1.3 Verify rejection, recovery, operation history and stale ownership with focused tests.

## Delivery

- [ ] 2.1 Checks — Run focused compiler, routing and host regressions, native and both WASM parity, locked desktop verification and guarded real-engine playback with no sound device. Run `pnpm spec:check`, lint and whitespace checks. Keep hardware and unrun checks visible.
- [ ] 2.2 Licensing — Check existing scope, provenance and runtime dependencies.
- [ ] 2.3 Review — Resolve independent review findings and repeat affected checks.
- [ ] 2.4 Evidence — Update `openspec/specs/csd-generation/evidence.md`, the gesture matrix, roadmap and parity inventory.
