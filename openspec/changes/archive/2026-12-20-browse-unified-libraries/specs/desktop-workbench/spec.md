## ADDED Requirements

### Requirement: Browsing libraries and project SoundObjects

The desktop SHALL provide separate dockable Libraries and Project SoundObjects panels with scoped selection and read-only inspection.

#### Scenario: Find an item

- **WHEN** the composer opens Libraries and filters by type and text
- **THEN** the current user store shows matching entries or an explicit empty or failure state and selection can show the current item

#### Scenario: Inspect a shared definition

- **WHEN** the composer invokes Project SoundObjects from Window or F4
- **THEN** the panel lists the active project’s definitions independently from the user store and leaves history unchanged

#### Scenario: Ignore stale results

- **WHEN** the search, selection or project changes while a request is pending
- **THEN** an older reply cannot replace the current view or change either store
