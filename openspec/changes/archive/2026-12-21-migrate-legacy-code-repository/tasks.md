## 1. Implementation

- [x] 1.1 Migrate an eligible existing codeRepository.xml exactly once into the shared SQLite schema and record provenance atomically.
- [x] 1.2 Verify compatible XML, ordering and text, respect interrupted state, preserve legacy bytes and test retry, stale writers and rollback.

## Delivery

- [x] 2.1 Checks — Run the focused scenarios, affected workspace checks, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Confirm dependency scope, existing provenance and distribution obligations.
- [x] 2.3 Review — Resolve independent adversarial findings and rerun affected checks.
- [x] 2.4 Evidence — Record results and limitations in `openspec/specs/host-execution/evidence.md`.
- [x] 2.5 Visual — Compare matched captures for affected views or document why no screenshots change.
