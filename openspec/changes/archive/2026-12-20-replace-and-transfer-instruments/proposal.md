## Why

The Orchestra row menu lacks Cut, standalone instrument file exchange and Replace with Generic. Users need to rearrange and exchange authored instruments without losing references or unsaved edits.

## What Changes

Support protected replacement and Cut through history, plus .binstr import and export using the existing GenericInstrument and BlueSynthBuilder transfer boundary. Defer additional instrument families to their own editing and transfer checks. Live replacement is Phase 101.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` covers Reversible instrument replacement.
- `desktop-workbench` covers Orchestra row transfers and replacement.

## Impact

Portable project editing, desktop project sessions, GPUI and differential coverage. Keep existing file formats and host boundaries.
