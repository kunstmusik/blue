## Why

Fit a finite Track recording to a musical duration and choose whether its pitch follows playback speed.

## What Changes

- Offer Fit to Beats on finite excerpts and switch between Original, Sync and Re-Pitch with stable history and XML reload.
- Check real rendered duration, pitch, excerpt edges, table allocation and playback from inside a clip.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Calibrate and stretch Track audio clips.

## Impact

Keep source bounds, BPM calibration and requested mode on the clip through typed history. Use checked, bounded Csound tables for constant-tempo playback. Reject unsupported clock or source layouts explicitly. Keep waveform reads in source coordinates.
