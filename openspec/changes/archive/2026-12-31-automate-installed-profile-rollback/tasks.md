## 1. Disposable package verification

- [x] 1.1 Add a two-payload probe with private platform profiles, bounded readiness, owned shutdown, hashes and failure logs.
- [x] 1.2 Check legacy migration, settings, project and media, committed WAL downgrade and independent backup restore.
- [x] 1.3 Document the procedure and test platform paths, readiness and rejection without desktop input.
- [x] 1.4 Exercise verified Apple silicon payloads and record package identities and limits.
- [x] 1.5 Exercise verified Windows payloads in a disposable Windows session and record limits. See [Phase 418](../../../specs/rust-development/evidence.md#phase-418-windows-installer-rehearsal).
- [x] 1.6 Automate the [disposable Windows installer rehearsal](../../../../scripts/performance/README-installed-profile-rollback.md#disposable-windows-installer-rehearsal) and test rejection of untrusted sources, failed installer jobs, digest mismatches and occupied profiles.

## Delivery

- [x] 2.1 Checks — Run `python3 -I -B -m unittest discover -s scripts/performance -p 'test_*rollback.py'`, `pnpm exec openspec validate automate-installed-profile-rollback --strict --no-interactive` and `git diff --check`.
- [x] 2.2 Licensing — Confirm original tooling and existing fixture scope with no new dependencies.
- [x] 2.3 Review — Resolve independent review findings and repeat affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/rust-development/evidence.md` with results and unrun paths. See [Phase 401](../../../specs/rust-development/evidence.md#phase-401-installed-profile-downgrade-and-restore).
