## ADDED Requirements

### Requirement: Blue insertion menus in the Csound editor

The context menu of the Csound editors for Global Orchestra, Global Score, Tables, instrument code, UDO code, effect code and Blue Live code SHALL offer insertion of Blue variables and Blue opcodes.

#### Scenario: Insert a variable

- **WHEN** a user chooses a Blue variable with text selected
- **THEN** it replaces the selection in one undoable step

#### Scenario: Read-only editor

- **WHEN** the editor is read-only
- **THEN** no entry changes its text
