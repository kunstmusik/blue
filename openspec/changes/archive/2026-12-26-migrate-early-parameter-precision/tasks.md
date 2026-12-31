## Implementation

- [x] 1.1 Characterize historical XML and rendering paths for Volume and Send Amount and record counterexamples to lossy conversion.
- [x] 1.2 Exercise exact migration, missing and conflicting aliases, point and level bounds, both target kinds, reactivation, CSD and atomic failure on native Rust and both WASM targets. Check native private history and both public WASM edit replays, detached Send copies and Blue Live initialization.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:verify`, pnpm test, pnpm lint, pnpm spec:check and git diff --check.
- [x] 2.2 Licensing — Check provenance, unchanged distributions and notices.
- [x] 2.3 Review — Obtain independent adversarial review of data loss, conflicts, history, coverage, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/project-xml/evidence.md` and the migration disposition. Run `pnpm spec:ready migrate-early-parameter-precision` before archive.
