## Implementation

- [x] 1.1 Represent qualified unbound stereo startup and runtime processors with a single ordered projection and one receipt-driven transition. Use stable owner keys, physical strip and tap, and order with respect to Sends. Reuse it for inserts, copies, bypass, moves, removal and Undo across eligible chains.
- [x] 1.2 Materialize native rows from confirmed and proposed owners. Keep a retained processor and its control bindings independent of the site. Give copies and replacements distinct lifetimes. Preserve Master last, bypassed reservations and delayed retirement. Verify reorder across a Send, identity, failure recovery, automation isolation and held stereo audio.
- [x] 1.3 Verify rejection, recovery, operation history and stale ownership with focused tests.

- [x] 1.4 Check first drag and cancellation against admitted controls. Verify orphaned Solo recovery through partial Undo. Restrict a safety closure to the specific manual Send being switched off, including after preparation or delivery refusal.

## Delivery

- [x] 2.1 Checks — Run the locked portable and desktop suites, typed owner and order tests, and guarded silent host and GPUI checks with sound measured against a deterministic reference. Run `pnpm spec:check`, lint and whitespace checks. Keep hardware and unrun checks visible.
- [x] 2.2 Licensing — Check existing scope, provenance and runtime dependencies.
- [x] 2.3 Review — Resolve independent review findings and repeat affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/csd-generation/evidence.md`, the gesture matrix, roadmap and parity inventory.
