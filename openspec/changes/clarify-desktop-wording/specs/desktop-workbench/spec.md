## ADDED Requirements

### Requirement: Desktop wording and technical values

Blue SHALL distinguish display labels from persisted tokens and authored names, use consistent wording for equivalent commands and format project status comments for the active console language.

#### Scenario: Choose project defaults and inspect objects

- **WHEN** a composer chooses time or snap defaults or inspects a marker or Score object
- **THEN** familiar labels replace implementation tokens without changing serialized choices or authored names

#### Scenario: Read commands and status

- **WHEN** the user reads a count, permission action, picker command or console transcript
- **THEN** the wording reflects the count, intended operation or active language without changing the underlying action
