## ADDED Requirements

### Requirement: Project time rulers

The root score SHALL show the primary project time ruler and show a second row exactly when enabled. Both SHALL position major and minor marks according to the project time display, tempo, meter, sample rate and timecode settings. The two rows, object edges and pointer hit targets SHALL share a bounded beat axis, independent of app zoom.

#### Scenario: Read the same cue in two units

- **WHEN** a project opens at default magnification in 4/4 at 60 BPM with BBT above TIME
- **THEN** two 20-pixel rows at 100% zoom show measure 1 at beat zero, `1|2` at beat one and measure 2 at beat four, aligned with `0:00`, `0:01` and `0:04`
- **AND** the first four beats occupy 400 logical pixels for a short default score

#### Scenario: Select on the primary ruler

- **WHEN** the user selects beats 1 through 3 on the primary ruler
- **THEN** the primary row and score show the range and the second row stays clear
- **AND** a click on the second row leaves the range and history untouched
- **AND** one undo restores the original range

#### Scenario: Navigate local and unusual coordinates

- **WHEN** the user changes application or local magnification, views a nested score, or opens an unusually long project
- **THEN** ticks remain finite and bounded, local beats stay local, and navigation does not edit the saved project
- **AND** a disabled secondary ruler occupies no space
