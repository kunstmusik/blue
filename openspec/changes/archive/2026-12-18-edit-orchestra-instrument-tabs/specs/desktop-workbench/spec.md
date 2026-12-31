## ADDED Requirements

### Requirement: Selected GenericInstrument editor

The desktop Orchestra SHALL display the arrangement beside the selected instrument and keep its editable body, global orchestra, global score and comments together with the existing project draft. It MUST expose embedded opcode text for inspection, retain other instrument classes and preserve draft safeguards when docked or floating.

#### Scenario: Edit multiple fields and return

- **WHEN** code, comments and global fields are changed across tabs and applied with score text
- **THEN** one history entry affects only the selected assignment and edited project fields, with the correct state after undo, redo and reopening

#### Scenario: Protect hidden fields

- **WHEN** the user cancels a switch or a prompt is superseded by further edits
- **THEN** hidden fields and selection stay intact and no history entry is created

#### Scenario: Narrow or zoomed editor

- **WHEN** the editor is resized, detached or zoomed
- **THEN** the selected editor and arrangement stay reachable and tab changes use the active frame
