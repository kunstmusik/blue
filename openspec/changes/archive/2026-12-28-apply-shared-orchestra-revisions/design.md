## Context

Electron packages/blue-app/src/main/live-orchestra-reconciliation.ts and specs/131-dynamic-orchestra-crud/contracts/engine.md distinguish a requested voice from one acknowledged by the engine. Use the existing native protocol and the sealed shared compiler companion. Scheduled Score and launcher identities remain distinct.

## Decisions

Keep the host session as the sole owner of each prepared graph and outstanding request. Validate document and assignment continuity, candidate authority, current launcher wire revision and confirmed Mixer ingress epoch. Do not substitute a document revision or audible Mixer revision. Preserve scheduled behavior. Reuse the existing prepare, publish, inspect and cancel flow. Observe the active Orchestra generation when constructing subsequent requests, including shared audition. Preserve the previous voice for a confirmed rollback. An uncertain publication cannot be retried blindly or treated as successful.

## Risks and verification

Use disposable, opt-in silent fixtures to observe an old voice remaining audible and the first subsequent attack changing on the correct side of adoption. Verify cancellation, wrong owner, refused edits, rollback and recovery. Confirm the routing pass and Master order and check existing scheduled playback. Distinguish measured and simulated cases and keep unsupported transitions explicit.

## UI scope

No visible change. The host supplies typed admission and receipts for later desktop use.

## Constitution and license review

Original host code and test fixtures within existing licensing. No new dependency, service, device, runtime or authorization.
