## ADDED Requirements

### Requirement: Clojure libraries by permission

The host SHALL load a project's listed Clojure libraries only when Clojure is available and the user allowed that exact list.

#### Scenario: Allowed list

- **WHEN** the user allowed the list and a Clojure script runs
- **THEN** the libraries load once in the session before the script

#### Scenario: Not allowed

- **WHEN** the list was not allowed
- **THEN** the script fails with the reason and nothing is downloaded or started

#### Scenario: Library not found

- **WHEN** a library cannot be downloaded
- **THEN** the script fails with that library's name
