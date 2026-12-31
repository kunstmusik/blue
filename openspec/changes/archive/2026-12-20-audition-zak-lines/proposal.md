## Why

Audition must use the same Zak control channel behavior as ordinary playback.

## What Changes

- Preserve selected Zak lines and audible readers in an isolated audition snapshot.
- Check the generated control path and verify audio with a controlled null-engine fixture.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Zak audition isolation.

## Impact

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.
