## Why

A saved user PianoRoll should be reusable across compositions without importing a throwaway placement or overwriting a project definition. Its editing session belongs to the library item.

## What Changes

- Edit notes directly in a user library PianoRoll with the shared Piano Roll canvas, selection and validated note tools. One explicit user Save publishes through the existing native library service.
- Guard each interaction against owner changes, delayed completions and conflicts. Keep existing metadata and destinations intact.
- Start with direct objects only. Exclude nested sources, editing through Instance wrappers, new playback modes, placement audition and execution grants.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` extends typed note editing to a user library PianoRoll.
- `desktop-workbench` adds the owner-specific editing and publication workflow.

## Impact

Portable Rust, affected bindings, GPUI, regression fixtures and evidence. Keep XML formats, repository schema, engine protocol and release defaults.
