## ADDED Requirements

### Requirement: Effect dialog UDO authoring

The definition dialog SHALL stage UDO edits on its own candidate and publish them only with an accepted effect.

#### Scenario: Cancel an edit

- **WHEN** a composer stages local changes and cancels
- **THEN** the project and history stay unchanged

#### Scenario: Confirm mixed edits

- **WHEN** the composer accepts an effect containing interface, text and UDO edits
- **THEN** one project command records all the changes and replay uses the edited caller
