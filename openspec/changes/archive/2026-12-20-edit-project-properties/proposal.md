## Why

Project Properties needs to expose the per-project settings that composers use in Electron independently of machine preferences and Score Object Properties.

## What Changes

Add a center Project Properties editor with Information, Realtime, Disk Render, Media and Clojure sections. Register Cmd/Ctrl+7, preserve legacy layout keys and leave F3 scoped to Score Object Properties. Keep Program Settings and new host consumers as separate work.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` covers Project property edits.
- `desktop-workbench` covers Project Properties editor.

## Impact

Portable project editing, desktop project sessions, GPUI and differential coverage. Keep existing file formats and host boundaries.
