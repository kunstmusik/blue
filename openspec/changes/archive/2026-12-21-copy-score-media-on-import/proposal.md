## Why

A project that requests local media copies should be able to import a Track recording without relying on the original path.

## What Changes

- Respect the saved project's copy preference for Score Track media selection and record the resulting project-relative path.
- Exercise identical and different collisions, unsupported sources, cancellation, failure, undo and reopen.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Import media into a saved Score project.

## Impact

Keep host copying and staged cleanup separate from project history. Use the existing native picker and Score presentation. No automatic moving or deletion of existing media.
