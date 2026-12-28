## Context

Compare Electron packages/blue-app/src/main/live-orchestra-reconciliation.ts and the existing Orchestra editor. Assignment identity differs from display order, private address, instrument number and strip index.

## Decisions

Keep one ordered delivery path. Route requests, acknowledgments, rollback, cancellation and visible state by admitted assignment identity. Preserve earlier held notes. Compare each committed source with the confirmed body when reusing a powered session. Reject a stale assignment or generation without committing a competing draft.

## Risks and verification

Test selection, stale requests, refusal, history and parked replay with independent targets. Verify selected bodies on the Clip-first path with silent measured sound and the existing singleton path. Distinguish simulated checks, real silent engine captures and any unavailable hardware or platform evidence.

## Electron UI reference

Compare Electron at de98c60a3 in packages/blue-app/src/renderer/components/workbench/panels/orchestra/InstrumentEditorPanel.tsx and use-live-orchestra-apply.tsx. Reuse the matched stopped and edited captures from Phase 316c for the unchanged toolbar. Verify target changes through the running controller separately.

## Constitution and license review

Original Rust and tests under existing terms. No new dependencies, assets, native services or grants.
