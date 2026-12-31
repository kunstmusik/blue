## ADDED Requirements

### Requirement: Project UDO list and signature commands

An editable project SHALL expose list and signature commands in UDOs and allow resizing the list without changing project history.

#### Scenario: Apply a complete draft

- **WHEN** a user changes a signature and body and applies
- **THEN** one project operation updates the selected overload and undo restores all fields

#### Scenario: Guard removal

- **WHEN** a removal request is cancelled or superseded
- **THEN** no other row or pending draft is removed
