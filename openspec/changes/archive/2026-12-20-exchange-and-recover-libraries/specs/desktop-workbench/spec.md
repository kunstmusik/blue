## ADDED Requirements

### Requirement: Library exchange and recovery

The desktop SHALL import, export and recover user libraries compatibly with Electron while protecting originals, active clients and unsaved drafts.

#### Scenario: Review imports

- **WHEN** the composer selects an import with conflicts, duplicates or invalid entries
- **THEN** the composer can review the proposed changes before writing and cancellation preserves the existing library

#### Scenario: Export safely

- **WHEN** the composer requests export to a new or existing destination
- **THEN** the host uses the expected legacy filenames and preserves existing data on rejection or cancellation

#### Scenario: Recover storage

- **WHEN** opening or updating encounters a damaged store or stale revision
- **THEN** the UI exposes a safe explicit choice and protects the original and any unsaved draft
