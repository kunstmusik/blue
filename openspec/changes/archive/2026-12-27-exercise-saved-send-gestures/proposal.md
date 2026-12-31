## Why

Separate tests cover the Send editor and the shared engine. A key or pointer gesture must still reach the saved path through the real desktop and project history.

## What Changes

- Exercise a saved Send from the workbench using real control events and a captured stereo performance.
- Verify cancelled gestures, one history action on commit, Undo and Redo while the same Score or Clip continues.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Use the Send editor on a playing saved mix

## Impact

A typed project command alone can bypass focus, preview, release or history handling. Keep existing project XML, disk rendering, grants and editing history unchanged.
