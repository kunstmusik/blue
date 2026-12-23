## ADDED Requirements

### Requirement: Dropdown Items and Lines editors

The BSB property sheet SHALL offer Electron's Dropdown Items and Lines editors wherever the interface can be designed.

#### Scenario: Edit in the property sheet

- **WHEN** a dropdown or Line Object is selected in Edit Mode
- **THEN** its entries appear below its properties with add, edit, reorder and remove controls, and each committed change is one undo step

#### Scenario: Draft settlement

- **WHEN** a name or value is being typed and the author selects another widget, presses Escape, undoes or closes the window
- **THEN** the draft settles by the same rules as the other property fields

#### Scenario: Invalid entry

- **WHEN** an author enters a duplicate line name, an invalid range or an entry that is still referenced
- **THEN** the sheet explains the problem and keeps the previous value

### Requirement: Live BlueX7 editing

Editing BlueX7 voice values during a compatible performance SHALL be heard without restarting playback.

#### Scenario: Sounding and later notes

- **WHEN** a voice value changes during playback
- **THEN** output level, feedback, modulation depth and operator enables affect sounding notes and the other values affect the next note

#### Scenario: Whole voice

- **WHEN** the author imports or resets a voice during playback
- **THEN** the complete voice reaches the engine as one change

#### Scenario: Automated control

- **WHEN** automation owns a BlueX7 control
- **THEN** manual editing stays refused and the automation continues

#### Scenario: Text edit

- **WHEN** the author changes BlueX7 post-processing code during playback
- **THEN** playback stops with the existing notice
