# Open project effect interfaces from Mixer

## Why

A musician needs to adjust one existing insert while working in the score, keeping other instances of the same effect separate.

## What Changes

- Open or refocus a native effect interface from the Mixer menu, Enter or a double-click. Bind one surface per project and entry ID. Reconcile close, reordering, removal and undo.
- Reuse the BSB performance controls, measurements, fonts and gestures in the fitted window. Preserve draft safety across save, focus, owner shutdown and replacement.
- Verify two Gain instances, no duplicate windows, close and replay, undo, cancellation, zoom and save/reopen with the shared Player.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` adds Project effect windows.

## Impact

GPUI desktop only. No new XML, package, runtime control transport or library APIs.
