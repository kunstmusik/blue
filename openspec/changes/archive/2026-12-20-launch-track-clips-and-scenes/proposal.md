## Why

A project needs a real playback path from the Clips grid.

## What Changes

Launch supported pitched clips or scenes, stop one Track or all Clips, and show pending and applied changes using the negotiated shared engine. Respect quantization, loop and one-shot behavior.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `csd-generation` — Compile a fixed synth graph from committed data.
- `desktop-workbench` — Clip and scene launch in the Clips panel.

## Impact

Phase 98 affects blue-data, blue-host and the engine session, GPUI and regression coverage. Preserve existing XML and Electron release defaults.
