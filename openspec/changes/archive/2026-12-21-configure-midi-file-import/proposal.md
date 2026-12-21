## Why

Authors need to choose the streams and mappings before opening a project.

## What Changes

- Show stream settings for a selected MIDI file and open an independent unsaved project after validation and confirmation.
- Test rejection, cancellation, stale dialogs, selection and subsequent editing with undo and reload.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Configure MIDI import streams.

## Impact

The selecting workbench owns the dialog and the conversion until confirmation. A closed window cannot open the result. Import starts a document and does not add an undo step to an unrelated project.
