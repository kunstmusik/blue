## Implementation

Reconcile openspec/specs/rust-development/migration-readiness.md and platforms.md with openspec/electron-parity.md.

- [x] 1.1 Check inventory links, mixed statuses and named next checks against current Linux, Windows and macOS evidence. Include unresolved changes, device MIDI, physical zoom, multi-display restore, distribution and Windows engine results.
- [x] 1.2 Exercise rollback on disposable project copies and backups. Review lossless round trips, audio, performance and unsupported workflows. Record a reasoned eligibility assessment without changing release configuration.
- [x] 1.3 Test or explicitly leave open nested definitions, duplicate names, library payloads, unresolved objects and media. Close both disposable clients before rehearsing rollback with verified SQLite backup, migration state and sidecars, original hashes and referenced media. Set BLUE_VERIFY_USER_DATA_PATH and BLUE_LIBRARY_LEGACY to separate fresh temporary directories. Use synthetic accounts and no production services.

See the [measurement protocol and current results](../../../specs/rust-development/evidence.md#phase-215-desktop-measurement-protocol). Run the remaining application comparisons in an isolated account. A userData override alone does not redirect native home discovery.

## Delivery

- [x] 2.1 Checks — Run `node scripts/check-electron-parity.mjs`, `pnpm spec:check` and `git diff --check`. Separate simulated, runtime and physical results on macOS, Linux and Windows. Keep unavailable checks open with a next step in platforms.md.
- [x] 2.2 Licensing — Verify provenance, notices and unchanged distribution inventories against design.md.
- [x] 2.3 Review — Obtain independent adversarial review of failures, scope, evidence, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/rust-development/evidence.md`, electron-parity.md and the roadmap with results and limits. Run `pnpm spec:ready reassess-desktop-migration-gates` before archive.
