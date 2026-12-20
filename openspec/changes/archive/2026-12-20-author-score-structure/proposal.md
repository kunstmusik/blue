## Why

A composer starting with New Project needs to organize layers and write notes or patterns without editing XML or importing an example.

## What Changes

- Add typed Score Manager group and layer operations and create PianoRoll, PatternObject and nested PolyObject placements alongside GenericScore.
- Keep structural history, references and navigation consistent and begin the cumulative authoring check.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` covers reversible score structure authoring.
- `desktop-workbench` covers Score Manager and score creation.

## Impact

Portable score structure and history, native and WASM clients, GPUI Score Manager and timeline. No changes to user libraries or playback permissions.
