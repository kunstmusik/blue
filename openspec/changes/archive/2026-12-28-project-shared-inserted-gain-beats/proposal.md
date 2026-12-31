## Why

Shared Score and Clips playback can hold a project beat while audio frames continue. Applying the ordinary elapsed-seconds curve to this session would make the gain run ahead during a pause.

## What Changes

- Describe one eligible inserted Master Post gain in authored project beats for a matching shared launcher.
- Preserve separate ordinary Score clock and ownership proofs.
- Require an independently verified host path before delivering a shared gain.

## Capabilities

### Modified Capabilities

- `csd-generation` — Project and qualify an inserted shared gain using the prepared launcher clock.

## Impact

Portable live-routing projections and tests. No change to XML, saved CSD, engine transport or UI.
