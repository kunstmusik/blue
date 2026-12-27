## Shared placement prerequisite

- [ ] 0.1 Recheck the shared owner, ordered site and capacity contracts after 303a–303f. Rebase the scenarios on that implementation before adding gesture support.

## Implementation

- [ ] 1.1 Admit removal of the single saved Subchannel containing its original enabled Pre delay. Retarget the surviving manual Post Send to Master and restore the authored graph through Undo.
- [ ] 1.2 Remove the strip and processor atomically. Verify routing correction, no continued processing on the deleted strip, held stereo samples, fresh strip and delay lifetimes, stale controls, meters, previews, history, save and reopen.
- [ ] 1.3 Verify rejection, recovery, operation history and stale ownership with focused tests.

## Delivery

- [ ] 2.1 Checks — Run `pnpm rust:verify`, `pnpm rust:ui:verify`, focused model and session tests and guarded silent playback with stereo comparisons. Run `pnpm spec:check`, lint and whitespace checks. Keep hardware and unrun checks visible.
- [ ] 2.2 Licensing — Check existing scope, provenance and runtime dependencies.
- [ ] 2.3 Review — Resolve independent review findings and repeat affected checks.
- [ ] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md`, the gesture matrix, roadmap and parity inventory.
