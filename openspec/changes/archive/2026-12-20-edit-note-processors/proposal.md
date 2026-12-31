## Why

Change note processing without editing XML, preserving the processor order that determines the generated notes.

## What Changes

- Support ordered chain editing, field validation and structural changes on eligible targets.
- Provide an Electron-style dialog with explicit Save and Cancel. Exercise cancellation, stale targets and reversible history.
- Verify generated notes, native and WASM operations and XML reload.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Score note processor chains.

## Impact

Use document-scoped targets for Score, layers and objects where eligible. Keep independent modal drafts until Save and apply a typed operation only against the captured revision. Preserve embedded tunings, private text and named presets. No new script service or implied execution.
