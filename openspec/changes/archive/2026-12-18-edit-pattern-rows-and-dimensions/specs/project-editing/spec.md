## ADDED Requirements

### Requirement: Reversible pattern arrangement

A placed pattern SHALL allow atomic row addition, removal, reordering and changes of beat or subdivision count through the existing native and WASM document APIs. The final index of a move SHALL identify the requested destination.

#### Scenario: Rearrange whole patterns

- **WHEN** a user adds a row, reorders it, removes a row and undoes the changes
- **THEN** each row keeps its name, score, flags and steps and the original order and CSD return

#### Scenario: Resize a rhythm

- **WHEN** a user edits an axis to a count in 1–64
- **THEN** beat changes preserve the matching prefix and pad new steps with silence, subdivision changes clear the steps, and undo restores the displaced data
- **AND** a rejected, stale or unchanged operation leaves the document, revision and history intact
