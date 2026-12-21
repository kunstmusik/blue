## Why

A selection of unlike SoundObjects must support the same position edits as a selection of score text.

## What Changes

- Support shift, reverse, alignment, Follow the Leader and grouping on compatible SoundObject selections, and set subjective duration from validated objective measurements.
- Exercise mixed authored units, nested objects, host-free measurements, stale revisions and atomic history.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` — SoundObject selection geometry and measurement.

## Impact

Use the keyed Score walk and validate all coordinates before changing the first placement. Compare packages/blue-app/src/shared/project-editor/patch-score.ts. Preserve the original coordinate payload in each inverse. Do not launch a script for a duration command.
