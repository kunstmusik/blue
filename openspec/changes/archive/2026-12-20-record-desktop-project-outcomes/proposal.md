## Why

Compiler results alone cannot verify playback or rendered audio.

## What Changes

- Record compile, playback and offline audio evidence independently by exact original path and digest.
- Require evidence for each asserted outcome and keep unobserved stages unrun.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Desktop outcome attribution.

## Impact

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.
