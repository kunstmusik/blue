## Why

On macOS a partial HTTP body delayed a second ping by almost three seconds.

## What Changes

- Bound simultaneous local MCP work and allow an independent request to progress past one stalled client.
- Measure ping and shutdown with and without a partial body. Check saturated cancellation and preserve existing authorization.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Responsive local MCP service.

## Impact

Use a fixed number of workers with the standard cross-platform loopback listener, bounded bridge and existing cancellation. Keep protocol, credential and project checks. No additional platform bindings. Verify native behavior on macOS and track other platforms independently.
