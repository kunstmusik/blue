## ADDED Requirements

### Requirement: Open project recovery copies

The desktop SHALL accept .blue~ through ordinary project Open and drops. It MUST validate and confirm recovery, preserve the source, and open only a separate unsaved document without media or execution grants.

#### Scenario: Explicit selection

- **WHEN** the composer chooses a valid inactive .blue~ in File, Welcome or a drop
- **THEN** identify it as a recovery copy even if the original is newer and offer Cancel and Recover

#### Scenario: Missing original

- **WHEN** the original is missing for a direct selection or Recent Projects entry and a valid copy survives
- **THEN** explain the missing original and required .blue save before offering recovery

#### Scenario: Unavailable or changed file

- **WHEN** the original is inaccessible, the copy is invalid or active, or a path or initiating view changes while asking
- **THEN** refuse the unsafe recovery without treating access errors as absence or changing either file

#### Scenario: Save recovered work

- **WHEN** recovery succeeds and the user saves
- **THEN** suggest the original name and folder in Save As, accept only .blue destinations, refuse replacement, preserve the backup through cancellation, failure and success, and exclude it from Recent Projects
