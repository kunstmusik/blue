## Why

Moving a recording to a different Track should preserve its identity and route it through the destination.

## What Changes

- Support one undoable cross-Track AudioClip placement and preserve the authored excerpt and fades.
- Exercise mixed object order, invalid destinations, cancellation, save and reopen, and timing and audio comparisons.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Cross-Track AudioClip placement.

## Impact

Use the document-owned identity index and reversible placement. Keep mixed clip slots ordered, preserve other objects and reject invalid transfers before publication.
