# Desktop Workbench Delta

## ADDED Requirements

### Requirement: Score automation display modes

The Score toolbar SHALL offer Score, Single Line and Multi Line modes. Score mode SHALL display passive lines and preserve object interactions. Single Line SHALL emphasize the selected resolved line and show its points. Multi Line SHALL show the resolved lines and their points. Lines SHALL follow shared row and beat geometry and remain aligned after scrolling, resize and zoom.

#### Scenario: Inspect a selected line

- **WHEN** a composer switches from Score to Single Line on a row with multiple lines
- **THEN** the selected line is emphasized and its points are shown, while the other lines remain visible without handles

#### Scenario: Draw a quantized or stepped line at a viewport edge

- **WHEN** a composer scrolls through a discontinuity or a selected point lies near the viewport edge
- **THEN** the visible segments follow the committed curve and the displayed handle still refers to its original point

#### Scenario: Read point values in a floating panel

- **WHEN** a composer hovers a selected line's point near the edge of a floating Score panel
- **THEN** its beat, value and applicable unit appear beside the point within that window and disappear when the point or panel is no longer active

### Requirement: Score placement input ownership

Placement shortcuts, object and background context commands, background creation, and placement drags SHALL be available only in Score mode.

#### Scenario: Suspend placement commands in a line mode

- **WHEN** a composer changes from Score to a line mode with a placement selected, including in a floating Score window
- **THEN** placement shortcuts and pointer actions leave the placement untouched, and returning to Score restores placement input against current targets
