## ADDED Requirements

### Requirement: Bound offscreen Score object work

For a measured horizontal viewport the desktop SHALL avoid constructing distant SoundObject controls on ordinary redraws while preserving complete placement geometry and the controls needed for interaction.

#### Scenario: Dense range edit

- **WHEN** a user edits, undoes or redoes a range with only a fraction of the objects visible
- **THEN** distant controls outside the viewport and its safety margin are skipped without changing row heights, hit geometry or authored content

#### Scenario: Reveal distant objects

- **WHEN** the viewport moves, changes size or changes scale
- **THEN** newly visible objects can be selected and moved at their displayed positions with their original identities
