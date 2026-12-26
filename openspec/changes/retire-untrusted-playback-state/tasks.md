## Implementation

- [ ] 1.1 Consume typed projection faults before binding-change fallback or deferral. Preserve normal unsupported edits.
- [ ] 1.2 Exercise failures in desired controls, scheduled work and server observation. Test previews, stale replies, stopped passes and uncertain sends.
- [ ] 1.3 Verify edits and Undo survive retirement, then check clean replay with the silent engine.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Separate simulated, runtime and physical results on macOS, Linux and Windows. Keep unavailable checks open with a next step in platforms.md.
- [x] 2.2 Licensing — Verify provenance, notices and unchanged distribution inventories against design.md.
- [x] 2.3 Review — Obtain independent adversarial review of failures, scope, evidence, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [ ] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md`, electron-parity.md and the roadmap with results and limits. Run `pnpm spec:ready retire-untrusted-playback-state` before archive.
