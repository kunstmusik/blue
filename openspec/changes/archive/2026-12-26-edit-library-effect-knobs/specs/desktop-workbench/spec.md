## ADDED Requirements

### Requirement: Manual knob drafts for user library effects

The Library Item Editor SHALL present the authored Interface of a saved user effect with controls and let the composer edit eligible manual knobs using the shared control surface. Other controls SHALL remain read-only. The editor SHALL keep pending values and their undo and redo local to that item.

#### Scenario: Switch between effects

- **WHEN** a composer adjusts a manual knob, undoes and redoes the change, switches to a same-name effect and returns to the parked draft
- **THEN** the original draft retains its pending value and the other effect remains unchanged
- **AND** cancelled previews and retired editor requests cannot change either draft or the project

#### Scenario: Publish a combined effect draft

- **WHEN** the composer saves a changed gain and private opcode body together against the current stored revision
- **THEN** the item advances one revision and reopening shows the new knob value, fixed binding value and private body
- **AND** the project, existing Mixer copies and playback remain unchanged

#### Scenario: Keep the existing text route

- **WHEN** a saved effect has no interface widgets
- **THEN** the editor keeps Code first and omits the empty Interface tab
