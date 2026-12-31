## ADDED Requirements

### Requirement: Clojure library prompt

Blue SHALL ask before it downloads a project's Clojure libraries and remember an answer only for the same project file and the same list.

#### Scenario: First use

- **WHEN** a user plays a project that lists Clojure libraries
- **THEN** Blue names the libraries, versions and repositories and offers Don't Allow, Allow Once and Always Allow for This Project

#### Scenario: Changed list

- **WHEN** a library or version changes after Always Allow
- **THEN** Blue asks again

#### Scenario: Unattended request

- **WHEN** a render or a remote request needs libraries that were not allowed
- **THEN** it fails with a message and no prompt opens
