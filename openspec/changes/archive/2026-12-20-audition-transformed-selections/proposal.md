## Why

Selecting children can alter the source span and make a scaled or repeated ancestor play the wrong events.

## What Changes

- Preserve the authored timing of the selected placements when creating a disposable audition copy through transformed ancestors.
- Account for occurrence boundaries, classic overhangs, empty windows and the compiler work limit without evaluating excluded scripts.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `csd-generation` — Preserve transformed audition timing.

## Impact

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.
