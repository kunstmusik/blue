## ADDED Requirements

### Requirement: Populated panel commands

Blue SHALL track each panel command against its actual input context.

#### Scenario: Reveal

- **WHEN** an existing panel is requested again
- **THEN** the comparison checks focus, owner and duplicate count

#### Scenario: Unavailable state

- **WHEN** only an empty panel was inspected
- **THEN** populated interaction remains open
