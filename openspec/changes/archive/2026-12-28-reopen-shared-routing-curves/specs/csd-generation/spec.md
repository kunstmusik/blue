## ADDED Requirements

### Requirement: Reopen independent shared routing curves

The shared Mixer SHALL establish all supported saved routing controls at the current beat before the first audible block and preserve their separate target ownership.

#### Scenario: Reopen assigned controls

- **WHEN** a project contains eligible paired Send curves distinct from their manual fallbacks
- **THEN** every assignment is installed before launch and follows the shared clock through transport changes

#### Scenario: Release one curve

- **WHEN** one target returns to manual control
- **THEN** the remaining curves keep their identities and playback values and Undo reinstates the removed assignment

#### Scenario: Invalid admission

- **WHEN** one binding is missing or belongs to another generation
- **THEN** a partial graph cannot begin performing with manual values substituted for required automation
