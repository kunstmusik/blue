## Why

The desktop can author instrument scripts but cannot compile them for playback.

## What Changes

- Compile the enabled JavaScript instrument in the authorized project session and preserve its generated orchestra text.
- Verify literal output, failure and recovery across independent compilations.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `host-execution` — JavaScript instrument compilation in desktop projects.

## Impact

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.
