## Why

A composer switching to Always On during a shared performance loses the ready engine at Stop. Independent Score playback also releases every performer at Stop.

## What Changes

- Let an active shared performance retain its existing managed engine when the composer chooses Always On.
- Preserve independent Score retirement and explicit replay without automatic orchestra initialization.
- Keep cancellation, explicit Power and independent host permissions separate.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` extends safe Project Audio retention.

## Impact

GPUI Launcher, transport and server playback tests. No persistence, engine protocol or release changes.
