## Why

A composer can already drag and nudge a Track excerpt but cannot mark a source frame, inspect its time and then set the downbeat without typing seconds.

## What Changes

Add a local source cursor to the selected AudioClip waveform, a frame and seconds readout, single-frame inspection and an explicit Set Downbeat command. Preserve slip and boundary gestures.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Inspect source frames and set a Track clip's source start.

## Impact

Phase 257a changes only the lower GPUI editor. Keep the current media observation, permission, history, XML, playback and peak sampling contracts.
