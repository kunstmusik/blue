## Why

A preset flag appears to announce an audio change before startup. The power control omits the lifetime choice. Inactive dock tabs merge into the strip, empty processor actions appear highlighted, routing looks like a toggle, and search replaces useful results with a busy screen.

## What Changes

- Separate preset updates from acknowledged audio status and restore the Project Audio mode menu.
- Separate dock tabs at rest and reduce the space needed for hover close.
- Match Note Processor controls to their layer neighbors and make Virtual Keyboard routing visibly selectable.
- Retain results during library searches and publish only the current response.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench`: status, transport, panels and search behavior.

## Impact

GPUI controls, playback coordination, global audio settings and tests. Existing XML, history, SQLite schema, engine protocol and license boundaries stay in place.
