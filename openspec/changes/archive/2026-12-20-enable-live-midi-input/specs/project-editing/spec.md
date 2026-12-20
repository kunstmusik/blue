## ADDED Requirements

### Requirement: Editable MIDI input mappings

The document SHALL prepare revision-bound changes to key and velocity mappings, constants and tuning, and derive numeric note fields without host access.

#### Scenario: Apply a scale

- **WHEN** a valid replacement tuning is submitted and undone
- **THEN** the original mapping and scale are restored without changing Score content

#### Scenario: Stale mapping

- **WHEN** a patch targets an earlier revision
- **THEN** the document rejects it without releasing the redo branch
