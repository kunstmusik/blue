## Why

Authors need to inspect local instruments, navigate directories and preview recordings without changing project content.

## What Changes

- Provide a lazy File Manager with native roots, favorites, folder navigation and dispatch to the matching tool.
- Inspect SF2 instruments and presets in SoundFont Viewer, with copy and file selection.
- Provide an independent Audio File Player with local waveform, metadata, seek, pause and looping. Diagnose unsupported decoders.
- Check cancellation, malformed input, stale work, floating and project isolation.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Media utility panels.

## Impact

Keep file access in hosts and perform bounded inspection off the UI thread. Use a separate lifecycle for file preview with the existing engine. Never start project playback, execute file contents as project code, or grant a project media access through preview. Limit formats to tested native decoding and document the Chromium difference.
