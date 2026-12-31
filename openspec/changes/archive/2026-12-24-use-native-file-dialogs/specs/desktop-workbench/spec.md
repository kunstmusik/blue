## ADDED Requirements

### Requirement: System file dialogs with types and a starting folder

Every file and folder choice SHALL use the system's dialog with the owning window as its parent. A dialog SHALL offer the file types that its command accepts and start in a useful existing folder where the system allows it.

#### Scenario: File types

- **WHEN** a user opens a dialog for one kind of file
- **THEN** the dialog offers that kind, and All Files where Electron offers it

#### Scenario: Starting folder

- **WHEN** the command has a current file, a folder used earlier in the session or a saved project
- **THEN** the dialog starts there

#### Scenario: Cancel

- **WHEN** a user cancels a dialog
- **THEN** nothing changes

#### Scenario: Dialog cannot open

- **WHEN** the system has no file dialog service that Blue can detect
- **THEN** a message says so
