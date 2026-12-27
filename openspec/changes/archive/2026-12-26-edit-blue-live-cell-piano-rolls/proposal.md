## Why

Blue Live already creates PianoRoll cells. A performer needs to change their notes without changing which cells will trigger or disturbing the current Live Code draft.

## What Changes

- Edit notes directly in a Blue Live cell PianoRoll with the shared Piano Roll canvas, selection and validated note tools. One approved note gesture publishes through existing project history.
- Guard each interaction against owner changes, delayed completions and conflicts. Keep existing metadata and destinations intact.
- Start with direct objects only. Exclude nested sources, editing through Instance wrappers, new playback modes, placement audition and execution grants.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` extends typed note editing to a Blue Live cell PianoRoll.
- `desktop-workbench` adds the owner-specific editing and publication workflow.

## Impact

Portable Rust, affected bindings, GPUI, regression fixtures and evidence. Keep XML formats, repository schema, engine protocol and release defaults.
