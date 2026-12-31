## Why

A performance needs to move individual Tracks between Score and Clips on one clock.

## What Changes

Launch over a playing Score and return to Score at the running position. Support starting from Clips and joining the Score on the same owner. Verify cancellation, replay and explicit failure.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `csd-generation` — Use the same compiled revision for eligible fixed synth events and Clips.
- `desktop-workbench` — Score and Clips handoff in the Clips panel.

## Impact

Phase 99 affects blue-data, blue-host and the engine session, GPUI and regression coverage. Preserve existing XML and Electron release defaults.
