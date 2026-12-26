## Why

Phase 187 and the live voice work cover imports and manual edits. A disabled automated control still needs to show what the current engine actually reports.

## What Changes

Add bounded worker-side sampling of confirmed exported channels in blue-host. Project read-only automated values into the open Orchestra BlueX7 editor during ordinary Project Play. Keep manual edits and held-note timing unchanged. Exclude powered input and Track windows from this first slice.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — An open BlueX7 editor will display confirmed automated operator values from the current playback binding as read-only transient state.

- `host-execution` — The engine worker will sample only confirmed live channels while preserving command delivery and Stop.

## Impact

Phase 203b affects blue-host and the GPUI desktop workflow. Existing project XML stays compatible. No new dependency, permission or distribution change is proposed.
