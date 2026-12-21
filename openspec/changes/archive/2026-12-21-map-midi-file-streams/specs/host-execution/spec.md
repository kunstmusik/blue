## ADDED Requirements

### Requirement: MIDI stream mapping and grouping

Blue SHALL prepare a bounded import preview and build a new project from the same notes, selected streams, per-stream instrument IDs, note templates, trim settings and layer grouping.

#### Scenario: Trimmed stream

- **WHEN** the first note follows leading silence and trim is selected
- **THEN** placement moves to the first note and relative starts preserve absolute timing

#### Scenario: Invalid settings

- **WHEN** a stream is duplicated or a selected mapping is invalid
- **THEN** the import cannot publish a partial project

#### Scenario: Layer grouping

- **WHEN** the chosen grouping changes
- **THEN** the project uses that grouping with one layer per selected stream
