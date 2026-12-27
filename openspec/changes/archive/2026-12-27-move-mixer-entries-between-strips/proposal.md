## Why

A composer can move a Send to the end of a different strip or reorder entries on one strip. Moving an effect to another strip or putting a Send between two effects there currently requires a copy or another edit. A copy loses the identity of the original controls and editor.

## What Changes

- Add one portable, position-aware Mixer operation for internal effect and Send moves within a project.
- Validate the complete destination and routing before publishing one reversible edit. Preserve existing same-strip commands and independent transfers.

## Capabilities

### Modified Capabilities

- `project-editing` — Preserve Mixer entry identity through a move between compatible strips.

## Impact

The portable model, native and WASM adapters and typed JS consumer share the operation. No XML or playback protocol change. Desktop gestures and audible adoption are separate [Mixer checks](../../specs/desktop-workbench/live-mixer-gestures.md).
