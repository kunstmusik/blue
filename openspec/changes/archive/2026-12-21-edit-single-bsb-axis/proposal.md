## Why

Sending both coordinates from a keyboard command can write the interpolated value into an untouched automation lane.

## What Changes

- Provide additive typed setX and setY operations with one value and a widget key, keeping setXy for paired pointer gestures.
- Preserve the other axis's fixed and automated state through validation, live target selection, undo, redo and canonical reload.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` — Independent XY axis edits.

## Impact

Use the existing single-scalar binding path. Apply no parameter update to an untouched coordinate. Keep project history and existing serialized XY pairs compatible.
