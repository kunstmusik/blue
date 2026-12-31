## ADDED Requirements

### Requirement: Opcode manual and insertion

The Csound editor context menu SHALL offer Open Manual for the opcode at the caret and insertion of opcodes by category. The opcodes SHALL come from the installed Csound when it can be asked, and otherwise from the bundled table. Opening the menu SHALL NOT wait for Csound.

#### Scenario: Known opcode

- **WHEN** the caret is on an opcode with a known manual page and the user chooses Open Manual
- **THEN** that page opens in the system browser at the configured manual address

#### Scenario: No opcode

- **WHEN** the caret is not on an opcode with a known manual page
- **THEN** Open Manual is disabled

#### Scenario: Insert an opcode

- **WHEN** a user chooses an opcode with text selected
- **THEN** its name and argument types replace the selection in one undoable step

#### Scenario: Opcode without a category

- **WHEN** the installed Csound reports an opcode that the bundled table does not contain
- **THEN** the opcode appears under Other

#### Scenario: Csound cannot be asked

- **WHEN** the engine is missing, too old or fails to list opcodes
- **THEN** the menu offers the bundled names and inserts the name alone

#### Scenario: Invalid manual address

- **WHEN** a user enters a manual address that is not an absolute `https:` or `file:` address, or that has credentials, a query or a fragment
- **THEN** the address is refused with a reason and the saved address is unchanged
