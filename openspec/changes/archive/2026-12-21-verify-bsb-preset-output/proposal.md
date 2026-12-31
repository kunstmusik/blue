## Why

Selection feedback alone cannot prove that a recalled control is used by the next compile.

## What Changes

- Verify recall through the editor and check the generated parameter value in the next render.
- Exercise undo, redo and reopening the saved project without losing the selected preset or its bound value.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — BSB preset generation and persistence.

## Impact

Use a controlled instrument and committed state. Keep generation evidence separate from hardware and live replacement.
