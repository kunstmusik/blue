## Why

A composer launching Blue without a file needs to choose between starting a new project and returning to an existing one. The Rust desktop currently opens the starter score immediately.

## What Changes

- Show the Electron-style welcome screen on a normal launch. Keep direct project and Csound launches intact.
- Let users create a new project, open a .blue project or reopen one of the ten most recent projects.
- Allow removing entries without touching the projects. Keep the list in the Rust application's own preferences.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` changes startup, project launch and recent file behavior.

## Impact

Only the GPUI application and its local settings change. No changes to BlueData, XML, CSD generation, Electron settings or runtime permissions. Use the existing GPL-3.0-or-later application code and bundled icons.
