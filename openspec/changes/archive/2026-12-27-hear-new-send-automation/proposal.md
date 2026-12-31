## Why

Electron at 3f9ae2263 associates live automation with the confirmed routing owner in packages/blue-app/src/main/live-routing-reconciliation.ts. The held playback case in packages/blue-app/src/main/live-routing-controls.integration.test.ts covers a new Send. Native Blue Engine exposes live-mixer-route-automation-v1. An assignment made in a running Score can address a control that did not exist in the generated orchestra.

## What Changes

- Connect a newly created Send's Score lane to the confirmed running route.
- Serialize previews, curve edits and release with existing playback changes.
- Check history, cancellation, stale replies and heard behavior.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Audible automation for newly added Sends

## Impact

Audible automation for newly added Sends. No project format change.
