## ADDED Requirements

### Requirement: Shared desktop control styling

Blue SHALL give controls semantic color and type states, visible focus and accessible names. Workbench menus SHALL remain navigable at constrained sizes.

#### Scenario: Inherited component styling

- **WHEN** a shared Kit control overrides its enclosing text size
- **THEN** its Blue label or input uses the applicable role and retains its accessible name and action

#### Scenario: Constrained menu

- **WHEN** a dock popup exceeds the available height
- **THEN** the user can scroll to further commands and navigate them by keyboard without changing project state
