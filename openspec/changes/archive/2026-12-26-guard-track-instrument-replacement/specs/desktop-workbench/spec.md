## ADDED Requirements

### Requirement: Protect detached Track edits across same-name replacement

Detached Track instrument editors SHALL reject obsolete asynchronous responses across assignment changes.

#### Scenario: Same-name replacement

- **WHEN** a Track receives another instrument of the same name and kind
- **THEN** its one surviving editor reflects the replacement and a same-name sibling stays independent

#### Scenario: Obsolete reply

- **WHEN** an old import or close reply arrives after replacement and undo
- **THEN** it cannot change the restored instrument, dismiss a newer draft or consume redo

#### Scenario: Cancelled close

- **WHEN** a musician cancels a close prompt with unapplied code
- **THEN** the original draft remains recoverable in its frame
