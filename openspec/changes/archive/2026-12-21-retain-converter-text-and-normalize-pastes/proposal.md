## Why

A BOM can hide the first pasted row, bare carriage returns can merge rows, and closing the converter loses edited output.

## What Changes

- Normalize pasted line endings and an initial BOM, and retain editable input and output for the lifetime of the owning workbench.
- Exercise copy, paste, rejection without output loss, reopen and independent project windows.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — FTable clipboard conversion across dialog reopen.

## Impact

Keep text only in the workbench. Reuse existing clipboard commands and the quoted-field parser. No project mutation or durable settings.
