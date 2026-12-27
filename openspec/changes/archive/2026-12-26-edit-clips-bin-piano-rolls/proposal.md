## Why

Creating a PianoRoll in an empty Clips cell leaves the composer with an empty phrase. The current editor changes its clip properties. The bin needs a direct route to enter notes before launch.

## What Changes

- Edit notes directly in a Clips bin PianoRoll with the shared Piano Roll canvas, selection and validated note tools. One approved note gesture publishes through existing project history.
- Guard each interaction against owner changes, delayed completions and conflicts. Keep existing metadata and destinations intact.
- Start with direct objects only. Exclude nested sources, editing through Instance wrappers, new playback modes, placement audition and execution grants.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` extends typed note editing to a Clips bin PianoRoll.
- `desktop-workbench` adds the owner-specific editing and publication workflow.

## Impact

Portable Rust, affected bindings, GPUI, regression fixtures and evidence. Keep XML formats, repository schema, engine protocol and release defaults.
