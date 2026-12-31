## Why

The project chooser can forget the composer’s working location after a restart. A recovered project must keep its own Save As suggestion.

## What Changes

- Add the General field and integrate validation, Apply, Reset and Cancel.
- Verify the Open and Save As hierarchy including recovery, missing folders and session isolation.
- Check control sizing, keyboard focus and unaffected permission and file handling.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Preferred folder for project dialogs.

## Impact

Desktop Program Settings, project dialog defaults, preference storage and tests. The value is a location hint with no authority to read audio, run scripts, overwrite an existing project or move resources.
