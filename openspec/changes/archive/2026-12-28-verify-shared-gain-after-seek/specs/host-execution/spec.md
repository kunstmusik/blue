## ADDED Requirements

### Requirement: Reposition an inserted gain with a shared Score seek

An installed shared gain SHALL use the destination project beat on the first block of a successful Score seek without rewinding a sounding Clip.

#### Scenario: Seek in both directions

- **WHEN** the participating Score seeks forward and then backward while a Clip is held
- **THEN** both output channels track the new project position from each confirmed crossing
- **AND** the same active Clip advances in its own phase under the same gain owner
