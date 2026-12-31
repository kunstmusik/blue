## ADDED Requirements

### Requirement: Hear supported new inserts while editing a chain

The workbench SHALL use the dynamic companion on eligible empty stereo Mixer chains during ordinary Score playback. Commit, Undo and Redo SHALL route supported insertions, copies, changes of location, bypass and retirement to their current owner. Unsupported edits SHALL remain authored without implying audio adoption.

#### Scenario: Move an installed copy

- **WHEN** a supported processor is inserted, duplicated and moved to a Subchannel with a parallel Send
- **THEN** the output reflects each confirmed placement and the independent copy
- **AND** reversing the operations restores the prior levels with the same source sounding

#### Scenario: Preserve confirmed sound

- **WHEN** admission fails, publication is refused or a stale command completes
- **THEN** later changes do not misidentify the installed chain or silently replay an abandoned operation
