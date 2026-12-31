# Edit groups of score phrases

## Why

Arranging a passage requires moving several phrases together and reusing the passage in another layer. Independent moves can disturb the rhythm, split history and leave the wrong phrase selected.

## What Changes

- Select multiple GenericScores and move them with one snap and layer offset.
- Copy, cut, paste and remove supported phrases. Protect drafts and restore selection on history traversal.
- Exercise the same portable operations through native Rust, WASM, JavaScript and the desktop.

## Capabilities

### Modified Capabilities

- `project-editing` adds reversible multi-phrase operations.
- `desktop-workbench` adds selection gestures and clipboard commands.

## Impact

The new APIs are additive. Existing project XML, engine protocol and single-object tools remain available. The first clipboard is local to the workbench window. System text clipboard, non-GenericScore editors and new layer types are outside this change.
