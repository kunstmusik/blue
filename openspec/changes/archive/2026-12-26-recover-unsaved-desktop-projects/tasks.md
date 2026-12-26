## Implementation

- [x] 1.1 Implement leased, bounded crash records, safe .blue~ publication, redacted panic diagnostics and filesystem tests with interrupted sessions.
- [x] 1.2 Wire committed state, save, close and revert to recovery, offer abandoned copies and newer Java backups, and test stale work, cancellation and document isolation.
- [x] 1.3 Offer restoration or fresh installation for missing Examples and cover cancellation, restarts and competing files.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Verify provenance and dependencies against the design.
- [x] 2.3 Review — Independently review the integrated change, including failure cases and the Node boundary. Resolve findings and repeat affected checks.
- [x] 2.4 Evidence — Record results and limitations in `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots of the surrounding window. Record the closest Electron reference, native prompt ordering and differences. Track unobserved native dialogs in the platform inventory.
