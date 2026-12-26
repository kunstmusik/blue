## ADDED Requirements

### Requirement: Shared editor control and popup labels

Blue SHALL render standard button, checkbox, radio, select, dropdown and popup command labels including submenu contents at Body 13/16, with Callout 12/15 shortcuts. When Kit alone supplies the check state, submenu title, danger highlight or key badge, Blue SHALL retain that semantic control and record the styling constraint. Controls SHALL preserve accessible names, semantic states and action ownership.

#### Scenario: Inspect nested controls

- **WHEN** a user navigates controls, including disabled choices, and opens a dropdown
- **THEN** the inner label, selected value and choices follow their roles, focus stays visible and disabled actions cannot run

#### Scenario: Traverse a popup

- **WHEN** a user scrolls to checked, destructive and nested commands with the keyboard or pointer
- **THEN** state indicators, danger styling, names and shortcuts remain visible and dismissal or activation returns control to the correct owner without duplicate dispatch
