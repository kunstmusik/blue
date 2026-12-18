## ADDED Requirements

### Requirement: Rendering retained project content

Newly readable data MUST be preserved regardless of runtime availability. Generation SHALL use verified semantics or report a diagnostic when a requested operation needs unsupported behavior. A load or copy MUST NOT request host access.

#### Scenario: Unsupported execution in a valid document

- **WHEN** a readable score needs an unavailable runtime during generation
- **THEN** compilation reports the relevant limitation without producing an incomplete CSD or altering the project
