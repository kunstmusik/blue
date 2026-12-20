## ADDED Requirements

### Requirement: Orchestra row transfers and replacement

Orchestra SHALL offer guarded Cut, replacement and standalone .binstr import and export for supported instruments.

#### Scenario: Cut safely

- **WHEN** a cut is attempted
- **THEN** the clipboard changes only after successful project deletion and undo restores the original

#### Scenario: Round trip a file

- **WHEN** a composer exports and imports an eligible standalone instrument
- **THEN** the original stays intact and the new assignment is independent

#### Scenario: Cancel or reject

- **WHEN** a file operation is cancelled, malformed or stale
- **THEN** no pending draft, project or existing file is overwritten
