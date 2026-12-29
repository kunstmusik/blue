## 1. Windows file safety

- [x] 1.1 Pin Windows directory and file identities in blue-host and check desktop publication.
- [ ] 1.2 Exercise replacement, sharing violations, cleanup and successful retries in disposable fixtures. Require named Windows passes.
- [x] 1.3 Verify CSD and instrument stage ownership on cancellation and publication, including a moved output folder.

## Delivery

- [ ] 2.1 Checks — Run `pnpm rust:ui:verify`, host engine tests, workflow validation, `pnpm spec:check` and `git diff --check`. Record macOS, Linux and Windows results separately.
- [x] 2.2 Licensing — Confirm provenance, dependencies, notices and distribution inventories against design.md.
- [x] 2.3 Review — Obtain independent adversarial review of failure paths, ownership, Node requirements and helper responsibilities. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/rust-development/platforms.md`, `openspec/specs/desktop-workbench/evidence.md` and `openspec/specs/host-execution/evidence.md`. Run `pnpm spec:ready protect-windows-export-identity` before archive.
