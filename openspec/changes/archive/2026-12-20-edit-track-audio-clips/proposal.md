## Why

Compose directly with WAV recordings on the Score.

## What Changes

- Add a verified WAV to an empty Track location, reposition it on that Track and expose trim and fade handles.
- Exercise undo, redo, XML reload, cancellation, tempo and clipped playback.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Author Track audio clips.

## Impact

Use reversible typed operations for clip creation, placement, trims and fades. Bind previews to the captured project, Track and displayed time axis. Preserve the source file and refuse edits with unsupported clocks or an invalid fade envelope.
