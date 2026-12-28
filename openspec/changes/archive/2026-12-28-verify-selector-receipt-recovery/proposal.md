## Why

A missing acknowledgment after publication leaves the desktop uncertain which selector and gain the engine has adopted. Testing dispatch and a snapshot predicate separately does not prove session recovery.

## What Changes

Check how an ordinary Score session handles an unknown selector publication using a controlled engine peer. Require the same request, ownership and adoption evidence without repeating a write.

## Capabilities

### Modified Capabilities

- `host-execution` — Verify complete confirmation and fail-closed recovery of a selector pair.

## Impact

Existing Rust host tests and evidence. No additional ports, executable, dependency, engine protocol or media permission.
