## ADDED Requirements

### Requirement: Save a named processor chain separately

Blue SHALL save a nonempty valid processor draft as a named preset with independent undo and redo without publishing that draft to the attached chain.

#### Scenario: Cancel after Save As

- **WHEN** a user saves a preset and cancels the containing dialog
- **THEN** the preset remains available, the attached chain remains unchanged and undo restores the previous preset
