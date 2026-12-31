## Why

A shared launcher can own several simultaneous transports. A routing edit must keep each one on the same session and subsequent transactions must use the acknowledged Mixer revision.

## What Changes

- Validate both plans and capabilities before publication.
- Coordinate startup and the acknowledged Mixer revision for later transactions.
- Capture a held voice, change and restore the route, and check refusal and teardown.

## Capabilities

### Modified Capabilities

- `host-execution` — Admit shared routing in a single Project Audio session

## Impact

Existing Rust host-execution behavior, tests and delivery evidence. Keep XML, public project editing contracts and ordinary engine plans compatible.
