# Perform with the remaining BlueSynthBuilder controls

## Why

Existing instruments combine dials with sliders, selectors, files, text and envelopes. The performer needs the same stable targets, physical control bounds and single undo steps across those controls.

## What Changes

- Use the shared layout and gesture capture to edit horizontal and vertical sliders, both banks, checkboxes and XY with resolution and automation guards. Provide dropdown and subchannel selection with the original item identities.
- Edit text, paths and displayed numeric values with explicit commit, cancellation and stale checks. Support a host file picker. Keep authored labels and Value displays passive.
- Select and edit unlocked line data with point insertion, dragging, removal and endpoint rules. Test the combined surface with saved projects, preset recall and generated results.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — BlueSynthBuilder performance controls.

## Impact

GPUI Orchestra performance editing. Reuse the portable validation and history operations. No new runtime, library or asset.
