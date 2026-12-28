## ADDED Requirements

### Requirement: Hand a moved gain to a running multipoint curve

During eligible ordinary Score playback a moved startup gain SHALL retain its compiled writer. A confirmed multipoint automation edit SHALL use the project clock, exclude competing manual writes and allow an acknowledged return to manual control.

#### Scenario: Continue a held tone through a curve edit

- **WHEN** a composer moves the gain and applies a multipoint curve after playback begins
- **THEN** both output channels follow the curve at the current project beat and the held source continues
- **AND** an earlier manual gesture cannot overwrite the curve

#### Scenario: Undo the automation change

- **WHEN** Undo removes the curve and the manual value is confirmed
- **THEN** only a current manual gesture may adjust that gain
- **AND** project history can restore the original placement and saved state
