## Implementation

- [x] 1.1 Verify Java reader and writer provenance and reproduce the historical boundary against current Electron and Rust.
- [x] 1.2 Exercise nested folders and unsupported resource retention, conflicting types, ordering and atomic refusal. Verify current-format export against Electron and Rust. Test sibling names, depth, mixed order, shared database identity, revision and one-time startup.

## Delivery

- [x] 2.1 Checks — Run focused blue-host tests, `pnpm rust:libraries:test`, `pnpm test`, `pnpm --filter @blue/app build:main`, `pnpm rust:verify`, pnpm lint, pnpm spec:check and git diff --check.
- [x] 2.2 Licensing — Check provenance, unchanged distributions and notices.
- [x] 2.3 Review — Obtain independent adversarial review of data loss, conflicts, history, coverage, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/project-xml/evidence.md` and the migration disposition. Run `pnpm spec:ready verify-nested-library-migration` before archive.
