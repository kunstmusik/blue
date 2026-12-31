## Why

Blue already supports live route changes during standalone Score playback. The same gestures need to reach the confirmed Mixer when Clips or powered Project Audio owns the session.

## What Changes

- Bind shared live state and queue to confirmed startup only.
- Check successful and refused edits, history, transport joins, and teardown.
- Measure the shared audio result with the real silent engine.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Edit Mixer routes on the shared launcher

## Impact

Existing Rust desktop-workbench behavior, tests and delivery evidence. Keep XML, public project editing contracts and ordinary engine plans compatible.
