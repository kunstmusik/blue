## Implementation

- [x] 1.1 Exercise controlled capacity refusal at the delivery boundary, keeping the confirmed rack and authored edit distinct.
- [x] 1.2 Reject implicit retries through stale replies, unrelated edits and switches. Restore the confirmed presence through project history before a deliberate retry. Check healthy controls and stop and replay.
- [x] 1.3 Verify rejection, recovery, operation history and stale ownership with focused tests.

## Delivery

- [x] 2.1 Checks — Run the affected Rust host and desktop tests and both locked Rust suites. Distinguish controlled refusal from actual native exhaustion. Run `pnpm spec:check`, lint and whitespace checks. Keep hardware and unrun checks visible.
- [x] 2.2 Licensing — Check existing scope, provenance and runtime dependencies.
- [x] 2.3 Review — Resolve independent review findings and repeat affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md`, the gesture matrix, roadmap and parity inventory.
