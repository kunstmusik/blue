## Why

A Frozen Score placement retains a WAV, but its bar only shows a name. Composers cannot see where its audio ends or inspect a replacement at the same path.

## What Changes

Show bounded channel peaks behind the Frozen label, share the authorized Score overview cache and offer Refresh Waveform on a single Frozen placement. Preserve the independent Unfreeze command and missing-media workflow.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Inspect Frozen Score recordings without changing the project.

## Impact

Phase 257b extends the nonserialized keyed Score projection in blue-data and the GPUI media and timeline presentation. No changes to XML, WASM payloads, playback, grants or the lower Track editor.
