## Implementation

- [x] 1.1 Audit requirement and archive coverage, active delivery status and dead references. Preserve outstanding verification.
- [x] 1.2 Reconcile helper removal, playback retirement, CLI opening and XML retention with current code. Update the platform inventory.

## Delivery

- [x] 2.1 Checks — Run `pnpm test:governance`, `pnpm spec:check`, `node scripts/check-electron-parity.mjs` and `git diff --check`. No runtime changes or new platform qualification.
- [x] 2.2 Licensing — Verify documentation scope, provenance, notices and distribution.
- [x] 2.3 Review — Independently check against code and current requirements, including new Node requirements and expanded helper responsibilities.
- [x] 2.4 Evidence — Record results and limitations in `openspec/specs/rust-development/evidence.md`. Run `pnpm spec:ready reconcile-rust-contracts` before archival.
