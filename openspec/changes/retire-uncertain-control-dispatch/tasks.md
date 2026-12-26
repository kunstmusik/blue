## Implementation

- [ ] 1.1 Test unavailable permission and retired requests, including after a delayed picker reply. Verify once-only completion outside the lock.
- [ ] 1.2 Inject failure during launcher dispatch. Prove the unsent, uncertain and acknowledged paths, old replies and no duplicate fallback.
- [ ] 1.3 Recheck the ordinary success path and cancellation with targeted tests, then run the full desktop verification.

## Delivery

- [ ] 2.1 Checks — Run `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Separate simulated, runtime and physical results on macOS, Linux and Windows. Keep unavailable checks open with a next step in platforms.md.
- [ ] 2.2 Licensing — Verify provenance, notices and unchanged distribution inventories against design.md.
- [ ] 2.3 Review — Obtain independent adversarial review of failures, scope, evidence, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [ ] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md`, electron-parity.md and the roadmap with results and limits. Run `pnpm spec:ready retire-uncertain-control-dispatch` before archive.
