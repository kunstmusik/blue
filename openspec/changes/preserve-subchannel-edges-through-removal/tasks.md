## Shared placement prerequisite

- [ ] 0.1 Recheck the shared owner, ordered site and capacity contracts after 303a–303f. Rebase the scenarios on that implementation before adding gesture support.

## Implementation

- [ ] 1.1 Exercise the running Score path on separate main output, incoming Pre and Post, disabled Send and outgoing Send cases, including the combination. Retarget only surviving inputs to Master, remove the deleted strip’s own Sends and retain their identities for Undo.
- [ ] 1.2 Compare typed history, exact gate and target state, source and Send identity, revision, dirty state, save/reload and repeated Undo/Redo. Compare actual frame-aligned output and a fresh pass. Verify feedback rejection and no unauthorized stale write.
- [ ] 1.3 Verify rejection, recovery, operation history and stale ownership with focused tests.

## Delivery

- [ ] 2.1 Checks — Run focused model and host cases, including silent real-engine samples for affected paths. Run the locked Rust suites for changed production code. Run `pnpm spec:check`, lint and whitespace checks. Keep hardware and unrun checks visible.
- [ ] 2.2 Licensing — Check existing scope, provenance and runtime dependencies.
- [ ] 2.3 Review — Resolve independent review findings and repeat affected checks.
- [ ] 2.4 Evidence — Update `openspec/specs/host-execution/evidence.md`, the gesture matrix, roadmap and parity inventory.
