## Why

Produce a disk CSD or verified audio file from an immutable project snapshot.

## What Changes

- Offer disk CSD export and WAV rendering. Verify no-clobber, close and cancellation.
- Check cumulative authoring, undo, reload and playback. Measure real disk audio against expected notes, duration, channel count and silence.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Render to Disk and CSD export.

## Impact

Use the existing native Blue Engine and a dedicated worker for managed PCM WAV. Enforce output ownership at publication, keep runtime settings and cancellation separate from project history, and retain output diagnostics.
