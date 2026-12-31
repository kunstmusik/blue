## ADDED Requirements

### Requirement: Legacy code repository migration

Blue SHALL migrate an eligible existing codeRepository.xml exactly once into the shared SQLite schema and record provenance atomically.

#### Scenario: First open

- **WHEN** uninitialized storage has an eligible legacy document
- **THEN** the imported tree and audit record appear together and repeated opens do not duplicate them

#### Scenario: Failed migration

- **WHEN** the legacy source is malformed or another writer intervenes
- **THEN** existing content remains intact and retry is explicit
