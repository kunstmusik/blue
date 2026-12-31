## Why

Show where sound is present in each recording and repair missing references without changing clip timing.

## What Changes

- Display bounded waveforms with source offsets, looping and explicit missing or sampled status.
- Relink one clip using a verified source and test cancellation, undo, redo and reopen.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Preview and relink Track audio.

## Impact

Decode bounded authorized WAV peaks off the UI thread, keep previews separate from saved data and invalidate superseded work. Bind each picker to its own placement, project, revision and frame.
