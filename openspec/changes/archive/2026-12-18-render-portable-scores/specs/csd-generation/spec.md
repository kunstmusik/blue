## ADDED Requirements

### Requirement: Portable score generation

For supported events the portable compiler SHALL resolve numeric carry, relative starts and arithmetic, generate tracker notes from typed grids, and allocate per-render line tables and voices. It MUST preserve the source and report unsupported or invalid input without publishing partial output.

#### Scenario: Relative and computed notes

- **WHEN** a numeric i-event uses a supported prior field, relative start or bracketed expression
- **THEN** the resolved values follow the score reference before time transforms and note processing

#### Scenario: Tracker grid

- **WHEN** an active tracker contains configured columns and rows
- **THEN** generated notes follow its instrument, note template, step timing, ties and OFF boundaries

#### Scenario: Control lines

- **WHEN** a timeline contains multiple audible line objects
- **THEN** allocation respects authored numbers, reuses matching generated resources and limits phase playback to the selected region

#### Scenario: Invalid or unbounded input

- **WHEN** generation encounters invalid values, an unavailable voice or a work limit
- **THEN** the operation returns a diagnostic and leaves canonical XML and subsequent generation independent
