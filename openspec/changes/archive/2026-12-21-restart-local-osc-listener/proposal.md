## Why

Changing the preferred port requires stopping the only working listener.

## What Changes

- Allow explicit restart of the active loopback OSC listener from Settings and keep the old service on replacement failure.
- Test pending datagrams, modal guards, rebinding and ordered bundle dispatch.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Restart local OSC without losing a running listener.

## Impact

Bind replacement before retiring an active port. Preserve explicit start and session lifetime, project ownership, command set and loopback restriction.
