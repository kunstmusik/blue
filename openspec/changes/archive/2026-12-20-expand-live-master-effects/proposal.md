## Why

Phase 100 handles a single gain and requires a dry Master at startup. Qualify existing chains and multiple edits during playback.

## What Changes

- Prepare eligible nonempty chains and publish ordered changes on the live worker.
- Prove gain, ordering, bypass, rejection and recovery with real PCM.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Ordered live Master effects.

## Impact

Limit the initial extension to four stereo stateless lane assignments with finite gain. Preserve the default CSD and existing gate, meter and control bindings. Require confirmation before changing the runtime base.
