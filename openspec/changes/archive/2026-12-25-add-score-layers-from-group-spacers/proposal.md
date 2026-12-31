## Why

Adding a layer from the Score should not require opening Score Manager. Note processor targets also need to be discoverable.

## What Changes

- Offer a double-click target beneath each editable top-level group to append a layer in that group.
- Expose group chains on supported spacers and exercise layer controls independently of group controls.
- Test stable identity, undo and redo, dirty state and protected layouts.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Direct layer creation from the Score.

## Impact

Score interactions in the desktop workbench. Preserve project history and existing XML and CSD contracts.
