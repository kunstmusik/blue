## ADDED Requirements

### Requirement: Java score test lifetime

Blue SHALL evaluate only the selected Python or Clojure object and its enabled On Load in an authorized Java Test session.

#### Scenario: Isolation

- **WHEN** a selected script is tested twice
- **THEN** each invocation owns a fresh interpreter and unrelated project code stays dormant

#### Scenario: Denied

- **WHEN** a project has no Java grant
- **THEN** no helper starts and Test provides a diagnostic
