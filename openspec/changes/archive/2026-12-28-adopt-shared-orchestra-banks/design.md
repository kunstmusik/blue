## Context

Compare Electron packages/blue-app/src/main/live-orchestra-reconciliation.ts and the current native StockOrchestraRevision declaration and receipt contract. Retained voices and the Mixer run on the same clock.

## Decisions

Keep a single in-flight mutator and global request and generation fences while tracking the original, sounding and previous version separately per target. Verify startup before use, including target routing identities. Reconcile initialization failures to their actual target, even if another voice is selected. Do not replay uncertain writes.

## Risks and verification

Verify per-target state and rejection, cancellation and rollback in isolation. Capture sparse shared voices against independent stereo samples at adoption and the next attack without changing the running owner. Distinguish simulated checks, real silent engine captures and any unavailable hardware or platform evidence.

## UI scope

No visible change. This change concerns compiler or host behavior and its tests.

## Constitution and license review

Original Rust and tests under existing terms. No new dependencies, assets, native services or grants.
