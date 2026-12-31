## Implementation

- [x] 1.1 In apps/blue-gpui/src/engine/server/retirement.rs hold Machine compilation across a successful or failed worker exit, then deliver its late reply during replay. Check Stop and isolation.
- [x] 1.2 In engine.rs and engine/server.rs cancel outstanding Machine compilation on terminal retirement without changing the outcome.
- [x] 1.3 In workbench.rs reuse the snapshot and borrow current history, retaining editable-only admission, revocation and stale guards.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:test machine_apply`, server retirement and grant revocation cases, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Confirm unchanged GPL scope, dependencies and notices.
- [x] 2.3 Review — Obtain independent adversarial review of competing requests, stale replies, grants, cancellation and absence of new Node requirements or expanded helper responsibilities. Resolve findings and repeat checks.
- [x] 2.4 Evidence — Record tests and limitations in `openspec/specs/desktop-workbench/evidence.md` and run `pnpm spec:ready retire-machine-apply-compilation`.
