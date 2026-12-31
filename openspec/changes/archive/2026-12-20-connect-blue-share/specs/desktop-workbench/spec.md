## ADDED Requirements

### Requirement: Blue Share library workflow

The desktop SHALL provide separate import, export and management actions for instruments, effects and SoundObjects.

#### Scenario: Bring an item into the library

- **WHEN** a supported detail is explicitly imported
- **THEN** one independent copy appears in its library and the open project is unchanged

#### Scenario: Control remote writes

- **WHEN** an authenticated contributor confirms publication or removal
- **THEN** the selected item is used once and an uncertain outcome requires reconciliation

#### Scenario: Preserve data on failure

- **WHEN** a detail, category or publication request fails
- **THEN** the failure is visible without replacing an unrelated selection or changing the project
