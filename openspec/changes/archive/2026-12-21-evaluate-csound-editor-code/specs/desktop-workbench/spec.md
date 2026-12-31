## ADDED Requirements

### Requirement: Explicit Csound editor evaluation

Blue SHALL handle explicit evaluation in Global Orchestra, Global Score and Blue Live code with selected text, line or contextual orchestra block semantics.

#### Scenario: Selection

- **WHEN** the editor has a nonblank selection and the project has a ready session
- **THEN** an explicit shortcut queues exactly that text with the correct language

#### Scenario: No selection

- **WHEN** the caret is in an orchestra definition or score event
- **THEN** the editor uses the matching block or current line

#### Scenario: Unavailable

- **WHEN** a session is stale or unavailable
- **THEN** the edit remains intact and the request cannot start a session or reach another project
