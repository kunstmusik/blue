# Phase 65 — Mixer meter display

## Why

Composers need to see actual signal levels and overloads in Mixer, including when a strip is detached or the project uses more than two outputs.

## What Changes

- Expose persisted enablement and profile settings, calibrated strip meters and clear actions.
- Drive the display only from verified Phase 64 frames. Check constrained layouts, signal accuracy, stale frames and teardown.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` covers reversible meter enablement and display profile settings.
- `desktop-workbench` covers measured strip displays, calibration and transient resets.

## Impact

Completes the read-only meter path for project playback. Display state stays outside the score and history. Live parameter control, automation authoring and performance certification remain separate. Use original work in the existing license scopes. No new dependencies or assets are planned.
