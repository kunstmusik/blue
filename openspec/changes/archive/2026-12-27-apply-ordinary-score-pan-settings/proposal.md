## Why

Electron sends changes of stereo mode, pan law and off-center boost to a playing Score. Blue already exports those Csound channels but classifies these edits as requiring another Play. A held note cannot demonstrate the selected pan mode until the composer restarts.

## What Changes

- Bind mode by strip identity and law and boost by project in the existing ordinary stereo Score writer. Preserve the previous mix on rejection and seed repeats from confirmed settings.
- Verify previews, cancellation, typed history, correction and retirement using two signals in one silent managed capture. Keep shared and negotiated playback separate.

## Capabilities

### New Capabilities

### Modified Capabilities

- `host-execution` qualifies ordinary stereo Score panner settings and their ordered delivery.

## Impact

Native playback plan, blue-host startup and desktop Player. No generated stock or disk CSD change, project migration, panel change, new runtime grant or wire change.
