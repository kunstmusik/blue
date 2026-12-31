## ADDED Requirements

### Requirement: Close dock tabs on hover

A closable tab SHALL expose a close control on hover without moving its label or neighboring tabs. Closing SHALL respect the existing pane policy.

#### Scenario: Enter and leave a tab

- **WHEN** a pointer moves across eligible tab content
- **THEN** the close mark appears on hover and disappears on exit with stable layout

#### Scenario: Guard drafts

- **WHEN** a user requests close on a tab with protected pending work
- **THEN** the existing close decision owns the transition and cancellation keeps the work
