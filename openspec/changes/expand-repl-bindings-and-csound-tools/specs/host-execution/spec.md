## ADDED Requirements

### Requirement: Read-only project bindings in consoles

An authorized JavaScript, Python or Clojure console SHALL provide `blueData`, `blueProject` and `blueProjectDir` as a copy of the committed project data that Electron exposes.

#### Scenario: Read a property

- **WHEN** a user evaluates an expression that reads the project title
- **THEN** the console returns the committed title

#### Scenario: Change the copy

- **WHEN** a script changes a field of `blueData`
- **THEN** the project, its history and later evaluations are unchanged

#### Scenario: Project text that resembles code

- **WHEN** project text contains quotes, delimiters or a script expression
- **THEN** it arrives as text and nothing in it is evaluated
