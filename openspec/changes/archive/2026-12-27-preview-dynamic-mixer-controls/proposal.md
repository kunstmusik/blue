## Why

Committing a new return or Send reaches the routing companion, but dragging its level still lacks the preview available on existing Mixer channels. The desktop needs confirmation from the running pass before exposing a temporary change.

## What Changes

- Offer confirmed manual return and Send controls to the existing playback preview path.
- Cancel or supersede previews without replaying a stale control, publishing project changes or sending a control to a reused address.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Preview a confirmed dynamic Mixer owner during a drag.

## Impact

GPUI live Mixer state and the worker using the confirmed Rust host controls. No new project data or protocol.
