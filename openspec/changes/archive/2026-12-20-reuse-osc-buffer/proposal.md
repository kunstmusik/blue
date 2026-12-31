## Why

The loopback listener initializes a 64 KiB stack array on each receive poll, even when idle. A poll can process up to eight datagrams.

## What Changes

- Reuse one receive buffer per OSC listener and decode only bytes received.
- Compare short, maximum, malformed and successive packets across stop and restart.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — OSC datagram storage lifetime.

## Impact

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.
