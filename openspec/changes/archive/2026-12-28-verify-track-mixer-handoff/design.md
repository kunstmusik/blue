## Context

Use the Phase 273e, 292 and 313b evidence alongside packages/blue-app/src/main/live-mixer-reconciliation.ts. Routing adoption is distinct from reserving or returning a Track at a musical boundary.

## Decisions

Identify the current graph, Track, held activation and relevant transition receipts. Measure stereo audio on both sides of launch and route adoption. Preserve sibling phase and future scheduled attacks. Keep saved-loop wrapping and ordinary replay separately identified. Do not broaden device access.

## Risks and verification

Verify ordinary and powered launch orders, quantized launch and Return with routing changes and a held sibling. Check pause, wrapped playback, cancellation, Stop and replay with independent timing and signal references. Distinguish simulated checks, real silent engine captures and any unavailable hardware or platform evidence.

## UI scope

No visible change. The controls remain unchanged. This work exercises the existing shared coordinator through headless actions and silent audio.

## Constitution and license review

Original Rust and tests under existing terms. No new dependencies, assets, native services or grants.
