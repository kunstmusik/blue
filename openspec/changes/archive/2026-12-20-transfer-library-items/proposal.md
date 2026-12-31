## Why

Composers need to transfer existing material between user and project libraries and use it directly from the editors without changing an original by accident.

## What Changes

Connect typed library transfer, independent project insertion and linked SoundObject definitions. Preserve safe cut semantics, destination checks, stable identities and undo across editing and reload.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` covers shared project SoundObject operations.
- `desktop-workbench` covers transferring library items.

## Impact

Portable typed project operations, GPUI clipboard and drop handling and the shared SQLite helper. Project edits use ProjectHistory. User storage has its own transactions.
