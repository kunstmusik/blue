## Why

A queued manual route value can drain after the engine evaluates a constant or finished automation curve. If that write clears the held value, an unchanged curve can stay silent indefinitely. The Electron route automation workflow in `packages/blue-app/src/main/live-routing-controls.integration.test.ts` relies on the same native backend.

## What Changes

- Restore active automation for a Send or Subchannel after an earlier manual write drains, including after a release and immediate reassignment.
- Advertise this guarantee separately so clients can identify engines with safe handoff.

## Capabilities

### Modified Capabilities

- `host-execution` — Confirmed Mixer automation at a performer boundary.

## Impact

Native Blue Engine routing, capability negotiation, tests and protocol documentation. No playback restart or change to project persistence.
