## ADDED Requirements

### Requirement: Live Machine controls and automation

Editing a Machine control or its private automation during playback SHALL be heard on every sounding placement of that Machine without stopping playback. A value that cannot reach the pass MUST stay in the project with a notice.

#### Scenario: Turn a knob on a held note

- **WHEN** a user turns a Machine knob several times while its note is held
- **THEN** each value is heard, and undo, redo and preset recall are heard the same way

#### Scenario: Several placements

- **WHEN** the edited Machine sounds through linked placements while an independent copy also sounds
- **THEN** all linked placements change and the copy does not

The desktop can play linked Instances only of a Both Machine and edits their source as a structural change, so this is verified on the engine plan.

#### Scenario: Edit Machine code or layout

- **WHEN** a user edits a Machine's code, widget layout or output mode during playback
- **THEN** playback continues with the code it was given, the edit is saved and a notice says that it is heard on the next Play

#### Scenario: Remove automation

- **WHEN** a user removes or disables a Machine curve during playback
- **THEN** the knob's value sounds at once and turning the knob is heard

#### Scenario: Add or edit automation

- **WHEN** a user adds or edits a Machine curve during playback
- **THEN** each sounding placement follows the new curve from its own current phase

#### Scenario: Placement added after Play started

- **WHEN** a user edits a Machine whose placement is not part of the running pass
- **THEN** playback continues, the edit is saved and a notice says that it is heard on the next Play

### Requirement: Sound Automation background lines and cursor

The Sound Automation editor SHALL draw every other enabled line behind the selected line and show the playback position of its placement.

#### Scenario: Several enabled lines

- **WHEN** a Machine has three enabled lines and one is selected
- **THEN** the other two are visible behind it and pointer gestures edit only the selected line

#### Scenario: Playing placement

- **WHEN** the placement sounds
- **THEN** a cursor moves across the plot at the placement's phase

#### Scenario: No position

- **WHEN** playback is stopped, or the placement is nested or outside the playback position
- **THEN** no cursor is shown
