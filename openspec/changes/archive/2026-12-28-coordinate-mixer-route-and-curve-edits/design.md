## Context

Phases 280 and 285 prove independent routes. Compare Electron live-mixer-reconciliation and the automation ownership rules before extending the overlap.

## Decisions

Treat the acknowledged route, automation owner and project intent separately. Never retarget by row. Refuse unsupported simultaneous changes without advancing audio state. Qualify changes to the automated site separately from unrelated topology.

## Risks and verification

Verify queued point edits, duplicate independence, stale replies and manual preview exclusion. Exercise handback, rejected edits and Undo with independent channel checks. Distinguish simulated checks, real silent engine captures and any unavailable hardware or platform evidence.

## UI scope

No visible change. Qualify playback and command behavior through existing controls and test seams.

## Constitution and license review

Original Rust and tests under existing terms. No new dependencies, assets, native services or grants.
