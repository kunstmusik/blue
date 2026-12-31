## Why

Authors need persistent defaults independent of project content, and a way to identify the app and open its manual.

## What Changes

- Open a single Settings window with Cmd/Ctrl+Comma, section navigation, Reset Panel, Cancel and Apply.
- Persist validated new-project author, mixer, realtime and disk audio defaults and playback follow outside project files. Preserve existing sessions and the Electron profile.
- Show About Blue with runtime and licensing details and provide Blue Manual with an explicit missing-manual diagnostic.
- Exercise invalid input, cancel, reset, restart, subsequent new projects and menu routing.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Program preferences and application information.

## Impact

Use native GPUI auxiliary windows and atomic app-specific preferences. Apply publication follows validation and successful persistence. Initialize clean new projects from typed validated values only. Keep existing playback and device configuration where a setting has no working consumer. Use local staged Blue documentation with its own license and report missing files. No external requests or automatic script execution.
