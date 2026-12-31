## ADDED Requirements

### Requirement: PatternObject in the score editor

The desktop SHALL show the selected placed PatternObject in the existing Score Object Editor with the reference grid, row controls, score preview and common object properties. It SHALL protect pending project text and invalidate stale playback on a committed pattern edit.

#### Scenario: Select and paint

- **WHEN** a composer selects a pattern and clicks or paints its grid
- **THEN** the beat ruler, row headers and step display stay aligned and one accepted gesture creates one undoable edit

#### Scenario: Cancel a stroke

- **WHEN** a composer presses Escape, releases outside, changes focus or loses the original viewport or binding before release
- **THEN** the preview clears without applying to this or a later selection
