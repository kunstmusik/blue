## Why

Composers synchronizing existing projects with picture need to choose timecode without changing the performance.

## What Changes

Expose project ruler formats and both toolbar readout modes. Commit the SMPTE rate and counting mode together.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` — validate reversible display edits.
- `desktop-workbench` — configure rulers and independent playhead formats.

## Impact

Portable timing operations, WASM declarations, desktop menus and a local ruler draft. No new XML fields or host capabilities.
