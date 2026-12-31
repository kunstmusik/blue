## Why

The workbench needs to distinguish processors on different sides of a Send. A Master-only projection can mistake a change on another strip for a no-op.

## What Changes

- Enable insert placement on eligible empty stereo Score sessions.
- Compare complete placements during queueing and confirmation. Retain clear feedback for unsupported work.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Use acknowledged insert positions during Score playback.

## Impact

Desktop admission, typed history, command routing and held playback tests.
