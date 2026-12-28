## Why

A pending Send move can outlive its source, its destination or the pointer gesture. A cancelled move should leave the composer's existing work intact.

## What Changes

Exercise Send drag cancellation, pending editor protection and stale destinations through the rendered Mixer. Guard conflicting commands during the gesture if necessary.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Preserve Send ownership when a move cannot finish.

## Impact

Desktop Mixer and controlled playback verification. No new runtime, system services or permissions.
