## Implementation

- [ ] 1.1 Inject gate and routed-owner faults. Verify rejected projections do not change gate memory, document or history.
- [ ] 1.2 Stage and validate strip and rack changes. Check removed muted strips, superseded revisions, cloned plans and independent startup bindings.
- [ ] 1.3 Test a fresh compilation and preserve ordinary unsupported-edit behavior and parity.

## Delivery

- [ ] 2.1 Checks — Run `pnpm rust:verify`, `pnpm spec:check` and `git diff --check`. Separate simulated, runtime and physical results on macOS, Linux and Windows. Keep unavailable checks open with a next step in platforms.md.
- [ ] 2.2 Licensing — Verify provenance, notices and unchanged distribution inventories against design.md.
- [ ] 2.3 Review — Obtain independent adversarial review of failures, scope, evidence, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [ ] 2.4 Evidence — Update `openspec/specs/csd-generation/evidence.md`, electron-parity.md and the roadmap with results and limits. Run `pnpm spec:ready validate-live-mixer-state` before archive.
