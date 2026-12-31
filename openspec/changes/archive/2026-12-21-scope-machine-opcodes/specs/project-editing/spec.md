## ADDED Requirements

### Requirement: Private Machine opcode authoring

Blue SHALL allow editing the private opcode collection of an editable Machine through typed history and the UDO tab.

#### Scenario: Edit code off

- **WHEN** a Machine is locked
- **THEN** private opcode edits are unavailable

#### Scenario: Same names

- **WHEN** two Machines have private definitions with the same name
- **THEN** an edit changes only the addressed collection

#### Scenario: Invalid operation

- **WHEN** the source placement changed or an edit failed
- **THEN** the project is unchanged
