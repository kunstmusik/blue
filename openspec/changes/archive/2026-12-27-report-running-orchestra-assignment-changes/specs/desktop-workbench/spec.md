## ADDED Requirements

### Requirement: Retained assignment feedback in a routed Score

During ordinary routed Score playback, Blue SHALL distinguish an instrument assignment change that waits for the next Play from a write to an already sounding strip. The composer MUST be told that held and later Score notes continue using the compiled assignments.

#### Scenario: Renumber or disable an instrument while a note is held

- **WHEN** the instrument number or enabled flag changes in the project during a healthy routed Score pass
- **THEN** Blue explains that the change waits for the next Play and the same pass continues with its original assignment for the held note and later compiled attacks
- **AND** Undo back to the compiled project restores its strip identity and clears the obsolete notice

#### Scenario: A new instrument takes the removed instrument's number

- **WHEN** an assignment is removed and a new assignment takes its old number before another compiled attack
- **THEN** the new strip cannot control the old voice or its later attack
- **AND** after Undo restores the original strip, its mute and release control the sounding owner without restarting playback

#### Scenario: Edit only the instrument name

- **WHEN** the composer renames the instrument without changing its assignment
- **THEN** the rename does not trigger the retained assignment notice
