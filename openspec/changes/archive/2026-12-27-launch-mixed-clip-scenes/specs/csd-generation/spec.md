## ADDED Requirements

### Requirement: Mixed Clip graph preparation

Blue SHALL qualify dry mixed scenes with a GenericInstrument at 1 and distinct prepared stereo targets without running scripts or reading media during Check Playback.

#### Scenario: Mixed graph after reload

- **WHEN** a numeric clip and two Original audio cells are reopened
- **THEN** the numeric notes target the authored instrument and both excerpts retain independent Track and reader identities

#### Scenario: Ineligible sibling

- **WHEN** a note addresses a generated reader or a recording requires unsupported processing
- **THEN** checking either kind of cell identifies the blocker and preparation refuses the whole graph before any media request
