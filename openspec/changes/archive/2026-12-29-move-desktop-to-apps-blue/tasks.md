## Implementation

- [x] 1.1 Check the pre-move push on GitHub and resolve any failures. Record the exact revision and outstanding checks.
- [x] 1.2 Move the desktop tree to apps/blue, update the ignore rule and verify file identity, executable name, Cargo identity and legacy settings discovery.
- [x] 1.3 Update CI, tooling, source export, dependency guards and packaging together. Check both the new source boundary and the old-path audit.
- [x] 1.4 Update maintainer guidance, current documentation and live spec references. Preserve archived and historical evidence.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:verify` through the standalone export, workflow tests, `pnpm test:governance`, `pnpm lint`, `pnpm spec:check`, parity links, staging and `git diff --check`. Separate hosted results from local checks.
- [x] 2.2 Licensing — Verify unchanged lockfiles, license inventory except manifest path and staged notice contents.
- [x] 2.3 Review — Resolve independent adversarial review of paths, scripts, upgrade continuity, scope and coverage. Repeat affected checks.
- [x] 2.4 Evidence — Record the move, compatibility limits and verification in `openspec/specs/rust-development/evidence.md` and update the roadmap.
