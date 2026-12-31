## 1. Installer dependency reuse

- [x] 1.1 Separate extraction scratch from the checked profile. Reuse dependency-aware native build inputs while preserving fresh release builds, artifact checks, downloadable per-commit installers, existing push and pull request triggers and superseded pull request cancellation.
- [x] 1.2 Check cold and warm behavior and invalidation, reject a probe that writes to the profile and retain verification of the installed payload and extracted AppRun on Linux. Distinguish workflow simulations from hosted package results.

## Delivery

- [x] 2.1 Checks — Run the affected checks, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Check actual dependencies, helper code and packaging against the design.
- [x] 2.3 Review — Resolve independent adversarial review findings and rerun affected checks.
- [x] 2.4 Evidence — Record measurements, coverage and limitations in `openspec/specs/rust-development/evidence.md`.
