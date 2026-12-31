## ADDED Requirements

### Requirement: Composited desktop contrast

The desktop SHALL guard application text and essential controls against contrast regressions in the applied theme and custom views. Ordinary desktop checks SHALL compare normal text against 4.5:1 and essential indicators against 3:1 without rounding up.

#### Scenario: Interact with a desktop control

- **WHEN** a reviewed control rests, receives focus, is hovered, pressed or selected
- **THEN** its applicable label, edge and focus colors are checked against the surfaces they touch
- **AND** a failure identifies the affected role and measured contrast

#### Scenario: Read layered colors

- **WHEN** a reviewed foreground or background has partial opacity
- **THEN** its contrast is measured after compositing the layers in paint order
- **AND** the check leaves project-authored colors unchanged
