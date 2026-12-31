## ADDED Requirements

### Requirement: Initial Score workspace and transport layout

The workbench SHALL honor stored layouts and give the Score the available space on initial and reset project layouts, independently of automatic draft selection.

#### Scenario: Open a score with an initial draft target

- **WHEN** opening with default layout or resetting windows
- **THEN** the bottom editor does not take space merely because an object is editable and minimized tools are reachable

#### Scenario: Return to a saved layout

- **WHEN** a user explicitly docked or revealed an editor
- **THEN** the stored state takes precedence and the same project and drafts remain available

#### Scenario: Constrained transport

- **WHEN** the readouts and controls cannot fit on one row
- **THEN** a wrapped layout preserves access, legibility and Score alignment

## MODIFIED Requirements

### Requirement: Electron transport layout

The desktop playbar SHALL follow Electron’s geometry, icons, typography, theme and states. It SHALL put playback on the left, center separate Playhead and Selection cards across the window and reserve the right for live controls. Unavailable capabilities SHALL be identified as unavailable. File, editing, view and dock commands SHALL stay accessible outside the playbar.

#### Scenario: Default project at standard width

- **WHEN** a project opens at 1200 logical pixels wide at 100% zoom
- **THEN** the 192-pixel Playhead and 256-pixel Selection cards have a 12-pixel gap and the pair is centered on the window midpoint
- **AND** the playback buttons use the shared blue palette, a filled stop glyph, an F for Follow and the repeat icon for Loop
- **AND** no project title, draft, history, save, panel or zoom command shifts the group

#### Scenario: Reading a range in project time

- **WHEN** the render interval runs from beat 1 to beat 3 at 60 BPM with the default ruler formats
- **THEN** Playhead shows `1.00` and `0:01.000` and Selection shows `1.00`, `3.00` and `2.00`
- **AND** clearing the interval restores three dashes
- **AND** the playhead follows the primary and secondary project formats and Selection follows the primary format

#### Scenario: Seeing the range on the score

- **WHEN** the user selects a passage on the root time bar
- **THEN** the ruler shows green and yellow endpoints with a translucent green interval
- **AND** the time cards preview the current interval during a drag and revert on cancellation
- **AND** an orange playhead follows playback

#### Scenario: Resizing and zooming

- **WHEN** the effective width drops below Electron's single-row threshold
- **THEN** the cards move above the controls where space permits and playback stays accessible without covering the dock content
- **AND** the current time and selection details remain available at 300% zoom in a 480×510 window
- **AND** displaced project, panel and view actions remain available through menus or shortcuts
