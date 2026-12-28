## ADDED Requirements

### Requirement: Preserve the intended Send through chain commands

Mixer keyboard and menu actions SHALL address the selected Send and chain without diverting text-editor shortcuts.

#### Scenario: Add and move a Send

- **WHEN** the composer adds a Send to a chain or chooses an explicit position for a move
- **THEN** Add appends and Move uses the chosen gap while retaining the moved owner
- **AND** a cancelled choice changes neither the project nor history

#### Scenario: Copy or reverse a Send command

- **WHEN** a supported command copies, bypasses or removes a Send
- **THEN** a copy has an independent identity and Undo restores the affected state and original references
