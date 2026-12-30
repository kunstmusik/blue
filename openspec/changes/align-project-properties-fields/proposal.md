## Why

Long inactive Notes and Advanced Settings hide their first lines inside a centered button. Title and Author also differ in height and text position.

## What Changes

- Start inactive multiline fields at the first line, wrap to the available width and bound overflow to the field.
- Align single-line Title and Author in editable and read-only projects, including the transition into editing.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Project Properties field layout.

## Impact

Only the desktop Project Properties view and rendered tests change. Existing editors retain ownership of drafts and history.
