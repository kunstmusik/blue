# Desktop Workbench Delta

## ADDED Requirements

### Requirement: Score layer automation target chooser

Eligible SoundObject and Track rows SHALL expose Automation (A) with their allowed target groups and current or other-row assignments. Choosing a target SHALL submit the validated assignment, move or removal for the row. The chooser SHALL expose Clear All for assigned references and Cleanup Missing for unresolved references eligible for cleanup. Its target groups SHALL reflect relevant arrangement and Mixer changes while Score remains open.

#### Scenario: Assign or move one named target

- **WHEN** a composer selects an available target or one owned by another eligible row
- **THEN** the target is assigned to this row and selected, the previous row no longer owns it, and the chooser distinguishes targets that share a caption
- **AND** choosing another row’s target preserves its enabled state and existing points, assigns the destination palette color and restores the original line on undo

#### Scenario: Inspect a linked Track

- **WHEN** a composer opens a Track's chooser
- **THEN** the chooser offers the Track's eligible owned instrument and any associated source channel, and Patterns rows offer no A control

#### Scenario: Dismiss an obsolete chooser

- **WHEN** the row, document or hosting window is replaced while the chooser is open
- **THEN** the pending command cannot act on another target and the chooser closes or reports the rejection in its current host

### Requirement: Selected automation line header

When the row has space and the selected reference resolves, its header SHALL show the line swatch, parameter name and access to its target path. Previous and next SHALL wrap around resolved assigned references, including when the saved selection is unresolved. Selecting a different line or changing its color SHALL use reversible project commands and survive save and reopen.

#### Scenario: Change the selected line

- **WHEN** a composer cycles past the last assigned line and changes the resulting line's color
- **THEN** the header shows the first line with its new color and undo and redo restore the corresponding header state

#### Scenario: Keep a compact row usable

- **WHEN** the row is shorter than the selected-line controls can fit
- **THEN** the A control stays available in the compact header

#### Scenario: Recover an unavailable selected line

- **WHEN** a tall row's saved parameter becomes unresolved while another assigned line remains eligible
- **THEN** the composer can cycle to the resolved line without reopening Score, and the saved selection changes only through the explicit command
