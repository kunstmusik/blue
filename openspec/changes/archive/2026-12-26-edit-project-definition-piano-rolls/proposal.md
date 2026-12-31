## Why

A composer needs to edit the notes of one shared PianoRoll and hear them through every linked Instance while an earlier independent copy keeps its own phrase. Publishing each gesture directly would bypass the existing definition draft.

## What Changes

- Edit notes directly in a Project SoundObject PianoRoll with the shared Piano Roll canvas, selection and validated note tools. One definition Save publishes through existing project history.
- Guard each interaction against owner changes, delayed completions and conflicts. Keep existing metadata and destinations intact.
- Start with direct objects only. Exclude nested sources, editing through Instance wrappers, new playback modes, placement audition and execution grants.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` extends typed note editing to a Project SoundObject PianoRoll.
- `desktop-workbench` adds the owner-specific editing and publication workflow.

## Impact

Portable Rust, affected bindings, GPUI, regression fixtures and evidence. Keep XML formats, repository schema, engine protocol and release defaults.
