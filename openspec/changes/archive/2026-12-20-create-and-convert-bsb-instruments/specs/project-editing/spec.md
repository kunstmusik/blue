## ADDED Requirements

### Requirement: Reversible BlueSynthBuilder creation and conversion

The portable document SHALL create a default BlueSynthBuilder and convert a GenericInstrument without replacing the assignment or losing its text, UDOs, gates or routes.

#### Scenario: Create and replay

- **WHEN** a default builder is added and the edit is undone and redone
- **THEN** its identifiers and default fields survive replay and XML reload

#### Scenario: Convert and protect

- **WHEN** conversion targets an existing GenericInstrument
- **THEN** the document preserves its identity and contents and rejects repeat conversion without a history change
