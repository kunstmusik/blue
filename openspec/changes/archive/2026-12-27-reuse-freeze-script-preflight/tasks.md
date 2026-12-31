## Implementation

- [x] 1.1 Collect Freeze needs once per render target per attempt and fail before authorization if isolation fails.
- [x] 1.2 Verify mixed selections, isolation failures, immediate permission, prompt cancellation and continuation, stale request suppression and revocation signalling.
- [x] 1.3 Verify a successful staged result is retired before publication when its job permission is revoked.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:test freeze`, locked desktop checks, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Confirm unchanged dependencies, services, distribution scope and notices.
- [x] 2.3 Review — Review the integrated authorization and worker paths independently, resolve findings and repeat affected checks.
- [x] 2.4 Evidence — Record work counts, failure coverage and limits in `openspec/specs/desktop-workbench/evidence.md`.
