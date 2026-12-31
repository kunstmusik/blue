## ADDED Requirements

### Requirement: BlueSynthBuilder instrument workbench

Orchestra SHALL present BlueSynthBuilder assignments with an Interface, Code and UDO view, separate comments and a scrollable performance surface using authored positions and rendered control bounds.

#### Scenario: Change a nested knob

- **WHEN** a user adjusts a nested knob and releases it
- **THEN** one history step updates its binding and the next render reflects the value, while cancelling a preview leaves the original sound intact

#### Scenario: Inspect the authored layout

- **WHEN** a group, label or control is rendered in a constrained or zoomed pane
- **THEN** text and readouts contribute to derived bounds without rewriting stored widget dimensions
