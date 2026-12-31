## Why

The GPUI transport groups the time readout with playback buttons and fills the remaining space with editor and layout commands. This shifts the clock, changes the visual states and makes familiar Electron controls harder to locate.

## What Changes

- Match the current Electron transport layout, typography, icons and state colors at a common viewport and zoom.
- Move project, zoom and panel commands to the relevant menus while preserving shortcuts and non-macOS access.
- Record Electron as the primary reference for the Rust port. Check the running reference alongside GPUI and keep the historical Java compatibility evidence.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` defines the project playbar's layout, display values and command placement.

## Impact

The GPUI shell and read-only timing projection use original code in existing license scopes. The Electron renderer is the reference. This does not change Electron, document serialization, project history or engine permissions.
