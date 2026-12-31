## ADDED Requirements

### Requirement: Historical library reference integrity

The loader SHALL resolve authored references against the source library and MUST NOT bind a stale reference to an identifier generated during migration.

#### Scenario: Unresolved target matches a future identifier

- **WHEN** an anonymous library object would acquire an ID already named by an unresolved Instance
- **THEN** reject the load at the reference and retain the prior project.

#### Scenario: Historical source aliases

- **WHEN** a reference identifies an anonymous library object uniquely
- **THEN** retain that target through canonical save and reload, and refuse an ambiguous source reference before publication.
