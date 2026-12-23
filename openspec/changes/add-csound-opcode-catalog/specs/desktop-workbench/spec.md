## ADDED Requirements

### Requirement: Opcode manual and insertion

The Csound editor context menu SHALL offer Open Manual for the opcode at the caret and insertion of built-in opcodes by category.

#### Scenario: Known opcode

- **WHEN** the caret is on a known opcode and the user chooses Open Manual
- **THEN** that opcode's manual page opens

#### Scenario: No opcode

- **WHEN** the caret is not on a known opcode
- **THEN** Open Manual is disabled

#### Scenario: Insert an opcode

- **WHEN** a user chooses an opcode with text selected
- **THEN** its name replaces the selection in one undoable step
