## Why

A composer can keep hearing an isolated selection after pressing elsewhere in the Score. The Follow shortcut also needs the same focus and repeat behavior as Electron.

## What Changes

Stop confirmed standalone auditions on a Score canvas press without consuming the gesture. Verify Follow Playback from project and detached windows, including repeat and text input.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — coordinate Score capture and Follow keyboard dispatch.

## Impact

Desktop input and existing playback ownership only. No project format, engine protocol or permissions change.
