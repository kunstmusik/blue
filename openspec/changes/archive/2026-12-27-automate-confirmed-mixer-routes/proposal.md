## Why

Electron at 3f9ae2263 associates live automation with the confirmed routing owner in packages/blue-app/src/main/live-routing-reconciliation.ts. The held playback case in packages/blue-app/src/main/live-routing-controls.integration.test.ts covers a new Send. Native Blue Engine exposes live-mixer-route-automation-v1. An assignment made in a running Score can address a control that did not exist in the generated orchestra.

## What Changes

- Bind automation to an acknowledged control created during ordinary stereo Score playback.
- Derive the native automation identity from that owner's token and incarnation inside the host.
- Preserve manual-write exclusion, stale-handle checks and a controlled return to the stored value.

## Capabilities

### Modified Capabilities

- `host-execution` — Automation on confirmed live Mixer controls

## Impact

Automation on confirmed live Mixer controls. No project format change.
