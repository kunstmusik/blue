## Why

Machine Test currently covers local score generation with incomplete support for scripted content.

## What Changes

- Generate Machine Test output with the same supported runtime gates as the selected project and an isolated instrument scope.
- Compare controlled score, audio and combined examples and verify stale result rejection. Keep external commands unavailable.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `csd-generation` — Machine preview runtime selection.

## Impact

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.
