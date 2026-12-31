## ADDED Requirements

### Requirement: Historical Equals and SubList values

The XML reader SHALL retain Equals text and signed 32-bit SubList starts. The editor MUST preserve imported rows on unrelated edits while applying current validation to newly authored values.

#### Scenario: Signed slice

- **WHEN** an imported start precedes the first note
- **THEN** store the signed value unchanged and slice safely from the first note.

#### Scenario: Literal replacement

- **WHEN** an imported Equals value is nonnumeric
- **THEN** keep the exact XML text on save and refuse unsafe numeric generation without executing it.
