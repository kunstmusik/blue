## Implementation

- [x] 1.1 Preserve CI and parity coverage in reusable workflows with read-only package jobs.
- [x] 1.2 Stage Blue, engine and libzmq alongside validated resources and notices on each native target.
- [x] 1.3 Produce macOS arm64 DMG, Windows x64 per-user installer and Linux x64 AppImage and Debian packages with commit or PR identity.
- [x] 1.4 Verify negative cases, local staging and workflow wiring. Record separate hosted build and install dispositions.

## Delivery

- [x] 2.1 Checks — Run `pnpm verify:release-workflows`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Verify provenance and dependencies against the design.
- [x] 2.3 Review — Independently review the integrated change, including failure cases and the Node boundary. Resolve findings and repeat affected checks.
- [x] 2.4 Evidence — Record results and limitations in `openspec/specs/rust-development/evidence.md`.
