# Desktop Workbench Delta

## ADDED Requirements

### Requirement: Multi Line automation range gestures

Multi Line mode SHALL select a time span across the eligible rows intersected by a marquee, including eligible rows without automation lines. A plain marquee SHALL select automation only. Shift SHALL explicitly include intersecting SoundObjects and audio clips. Dragging within the marquee SHALL move it and dragging an edge SHALL scale it, with grid snap, Cmd/Ctrl bypass and viewport-edge autoscroll.

#### Scenario: Preview a joint move

- **WHEN** a composer Shift-selects a range and drags it
- **THEN** the affected curves and selected placement bars preview the same movement while excluded items stay in place, then one valid release commits the edit

#### Scenario: Cancel an obsolete marquee gesture

- **WHEN** the composer cancels, the score path or mode changes, or the captured target, focus, geometry or host becomes obsolete during a transform
- **THEN** the view shows the committed state, revokes pending autoscroll, consumes gesture Escape before transport, and creates no history entry
