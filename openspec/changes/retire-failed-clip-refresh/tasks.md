## Implementation

- [ ] 1.1 Inject lock, wait and worker failures. Check both wakeups, Stop and independent restart.
- [ ] 1.2 Reject stale preparation and pending retries. Check acknowledgement bookkeeping, failed publication, Undo and no implicit fallback.
- [ ] 1.3 Run focused launcher tests and full desktop verification.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Separate simulated, runtime and physical results on macOS, Linux and Windows. Keep unavailable checks open with a next step in platforms.md.
- [x] 2.2 Licensing — Verify provenance, notices and unchanged distribution inventories against design.md.
- [x] 2.3 Review — Obtain independent adversarial review of failures, scope, evidence, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [ ] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md`, electron-parity.md and the roadmap with results and limits. Run `pnpm spec:ready retire-failed-clip-refresh` before archive.
