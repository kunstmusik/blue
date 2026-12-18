## ADDED Requirements

### Requirement: Score object inspector

The desktop SHALL present the properties of a supported single placement in the right dock in Electron field order. It SHALL support inspection and nested navigation for placed PolyObjects and reject stale field commits.

#### Scenario: Inspect and open a group

- **WHEN** a composer clicks a placed PolyObject and then double-clicks it
- **THEN** its properties can be inspected and the group opens to its own child layers

#### Scenario: History and navigation

- **WHEN** the composer changes an accepted property, navigates or traverses history
- **THEN** the inspector follows the current target without applying a previous target’s draft
