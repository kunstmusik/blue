## Why

Editing a phrase hides the selected object's properties. Switching editors can ask a composer to apply ordinary text even when audio is off. A disabled audio action can suggest that the engine has seen an object before it has loaded anything.

## What Changes

- Show audio differences only against a confirmed version in the current performance.
- Record ordinary editing through undoable project history without requiring an Apply decision. Keep the selected object's properties editable.
- Use the latest valid edits for a new Play and Save. Retain explicit decisions for real dialogs, unsaved files and independent library resources.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — audio feedback, ordinary editing, project text and inspector coordination.

## Impact

Rust desktop editor, menus, history coordination, playback feedback, documentation and tests. No new project format, engine command or permission.
