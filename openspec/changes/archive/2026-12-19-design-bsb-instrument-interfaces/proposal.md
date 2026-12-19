# Design BlueSynthBuilder instruments in Orchestra

## Why

The portable design operations need a desktop editor with the same local coordinates and measured control boxes as performance mode.

## What Changes

- Add an Edit Mode toggle, nested canvas navigation, widget insertion and removal, selection, keyboard movement, grid and snapped move and resize previews.
- Build the split Properties and Grid inspector. Settle valid property drafts through project history and preserve invalid text for correction.
- Exercise cancellation, nested coordinates, revision guards, one operation per gesture and restoration.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` adds BlueSynthBuilder design mode.

## Impact

Desktop Orchestra, GPUI views and tests. No change to the engine or file format.
