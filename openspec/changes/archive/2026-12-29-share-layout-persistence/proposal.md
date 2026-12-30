# Share layout persistence

## Why

The window and panel layout stores independently implement the same read bounds, background replacement and shutdown logic. Maintaining both copies risks losing a composer's latest layout when one path changes.

## What Changes

- Share bounded reads and atomic publication with one pending snapshot per destination.
- Keep separate writers, owner-specific validation, revision counters, warning destinations and quit hooks.
- Exercise replacement during publication and independent shutdown.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

None. The desktop-workbench layout contracts remain unchanged.

## Impact

Only internal GPUI storage and its tests change. Existing files, limits and public interfaces stay compatible. Zoom, Recents, project files and dependencies are untouched.
