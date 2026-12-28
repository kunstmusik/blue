## Shared placement prerequisite

- [x] 0.1 Recheck the shared owner, ordered site and capacity contracts after 303a–303f. Rebase the scenarios on that implementation before adding gesture support.

## Implementation

- [x] 1.1 Exercise the running Score path on separate main output, incoming Pre and Post, disabled Send and outgoing Send cases, including the combination. Retarget only surviving inputs to Master, remove the deleted strip’s own Sends and retain their identities for Undo.
- [x] 1.2 Compare typed history, exact gate and target state, source and Send identity, revision, dirty state, save/reload and repeated Undo/Redo. Compare actual frame-aligned output and a fresh pass. Verify feedback rejection and no unauthorized stale write.
- [x] 1.3 Verify rejection, recovery, operation history and stale ownership with focused tests.

- [x] 1.4 Check ordinary startup after saving outgoing Pre and Post Sends. Verify desktop selection, capability refusal and fixed or shared admission boundaries. Record CSD evidence.

## Delivery

- [x] 2.1 Checks — Run focused model and host cases, including silent real-engine samples for affected paths. Run the locked Rust suites for changed production code. Run `pnpm spec:check`, lint and whitespace checks. Keep hardware and unrun checks visible.
- [x] 2.2 Licensing — Check existing scope, provenance and runtime dependencies.
- [x] 2.3 Review — Resolve independent review findings and repeat affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/host-execution/evidence.md`, the gesture matrix, roadmap and parity inventory.
