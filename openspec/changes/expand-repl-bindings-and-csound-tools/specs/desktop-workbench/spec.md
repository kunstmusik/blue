## ADDED Requirements

### Requirement: Manual and insertion commands in the Csound editor

The Csound editor context menu SHALL offer Open Manual for the opcode at the caret and insertion of Blue variables, opcodes and Blue opcodes.

#### Scenario: Known opcode

- **WHEN** the caret is on a known opcode and the user chooses Open Manual
- **THEN** that opcode's manual page opens

#### Scenario: No opcode

- **WHEN** the caret is not on a known opcode
- **THEN** Open Manual is disabled

#### Scenario: Insert a variable

- **WHEN** a user chooses a Blue variable with text selected
- **THEN** it replaces the selection in one undoable step
