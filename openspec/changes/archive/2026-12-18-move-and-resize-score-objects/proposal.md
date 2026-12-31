# Moving and resizing a score placement

## Why

Changing a phrase’s start or length should preserve its text, timing units and identity, even alongside another phrase with the same name.

## What Changes

Move a single GenericScore within its layer and resize it from either edge. Keep the drag transient until release. Project new bounds, update playback and undo as one edit.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` covers moving and resizing a score placement.

## Impact

Blue-owned GPL-3.0-or-later work using the current Electron reference and existing dependencies. Keep the MIT data notice, XML compatibility, engine isolation, Java opt-in and release defaults.
