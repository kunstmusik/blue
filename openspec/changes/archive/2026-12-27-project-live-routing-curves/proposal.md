## Why

Electron at 3f9ae2263 associates live automation with the confirmed routing owner in packages/blue-app/src/main/live-routing-reconciliation.ts. The held playback case in packages/blue-app/src/main/live-routing-controls.integration.test.ts covers a new Send. Native Blue Engine exposes live-mixer-route-automation-v1. An assignment made in a running Score can address a control that did not exist in the generated orchestra.

## What Changes

- Project the selected routing parameter on the pass clock using existing curve evaluation.
- Preserve disabled, fixed and varying states and exclude ambiguous targets.
- Keep automation and topology changes separate.

## Capabilities

### Modified Capabilities

- `csd-generation` — Clock projection for automation on newly added Mixer controls

## Impact

Clock projection for automation on newly added Mixer controls. No project format change.
