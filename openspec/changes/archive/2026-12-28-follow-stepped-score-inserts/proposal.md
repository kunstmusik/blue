## Why

An authored STEP line holds its value until the next point. An existing gain pasted during playback should follow that line at the current Score time, just as a gain present at startup does.

## What Changes

- Admit a strictly increasing STEP line with inactive numeric resolution on the existing private stereo gain.
- Preserve step shape during projection, installation, point edits, handback and history.
- Verify rejection of unsupported shapes, clock and binding changes.

## Capabilities

### Modified Capabilities

- `host-execution` — Extend the ordinary Score private gain to authored STEP curves.

## Impact

Portable projection, host validation and tests. No change to stored content, native protocol, control types or shared performance.
