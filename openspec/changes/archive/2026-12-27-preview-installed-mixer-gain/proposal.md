## Why

A composer needs to hear a knob change before releasing it. A newly installed processor has no startup control writer. A queued preview can outlive a committed value when another revision becomes active.

## What Changes

- Give the current host pass an opaque preview handle for one confirmed, enabled manual gain.
- Reject stale writes and ensure earlier queued values cannot undo a later adoption, even after another revision. Verify cancellation and commitment before connecting the desktop gesture.

## Capabilities

### Modified Capabilities

- `host-execution` — Scope transient gain writes to the confirmed processor across publications.

## Impact

The Rust host and native engine use the existing scoped numeric protocol. No project format, desktop presentation or dependency changes.
