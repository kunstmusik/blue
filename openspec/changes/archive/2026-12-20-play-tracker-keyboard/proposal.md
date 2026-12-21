## Why

Keyboard note entry, octave and grid commands are missing from the Tracker editor.

## What Changes

- Provide focused Tracker note entry, octave adjustment, navigation and shortcut controls using Electron behavior.
- Verify grid edits, focus escape, generated notes and playback against a controlled reference.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Tracker keyboard note entry.

## Impact

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.
