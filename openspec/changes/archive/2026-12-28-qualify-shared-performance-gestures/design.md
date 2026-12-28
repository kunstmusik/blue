## Context

Compare the existing Phase 273g shared witness and Electron packages/blue-app/src/main/live-mixer-reconciliation.ts. A Score or Track gate may suppress events independently of a strip’s audio gate.

## Decisions

Track performer and activation identity, use distinct signal frequencies for held and triggered sources and compare both channels across each transition. Drive the visible controls where available. Isolate device simulation from application commands. Treat unsupported audio and mixed scene forms separately and rerun independent audition and disk checks.

## Risks and verification

Check Blue Live scene, virtual keyboard, Piano Roll and held MIDI through actual command paths and controlled input termination. Verify independent gate and release behavior and classify audio and mixed scene coverage separately. Distinguish simulated checks, real silent engine captures and any unavailable hardware or platform evidence.

## UI scope

No visible change. Existing performance gestures are exercised using the current panels and application actions.

## Constitution and license review

Original Rust and tests under existing terms. No new dependencies, assets, native services or grants.
