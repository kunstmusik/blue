# Show mixer channel inserts

## Why

Effect authors need to find the correct pre or post effect in a project and test its bypass, order and removal without editing XML.

## What Changes

- Install a Mixer panel in the existing GPUI registry and Window menu with Shift+F5. Retain one instance per editable project across close and dock changes.
- Use `workbench/mixer` to show channel groups, fixed Master, levels, current mute and solo state, output, activation and both insert lists. Address selections by stable keys.
- Expose bounded moves, bypass and confirmed removal through history. Exercise undo, redo, cancellation, pending drafts, stale callbacks and constrained geometry.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` adds Mixer panel and insert selection.

## Impact

GPUI and the desktop workbench guide. No model format or playback protocol changes.
