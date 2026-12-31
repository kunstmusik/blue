# Desktop Workbench Delta

## ADDED Requirements

### Requirement: Graphical Single Line automation editing

Single Line mode SHALL edit only the selected eligible line. Pressing empty line space SHALL preview an insertion and allow an immediate drag. Horizontal motion SHALL obey score snap and captured neighbor boundaries. Right-click SHALL remove subsequent points while protecting the first. A Shift-drag span SHALL support a horizontal move, edge scale and Cmd/Ctrl-drag value adjustment. A completed edit SHALL publish at most one history entry.

#### Scenario: Insert and drag a point

- **WHEN** a composer presses empty line space and drags before release
- **THEN** the point and readout follow the pointer within the captured bounds and release records one addition at the final value

#### Scenario: Cancel a local draft

- **WHEN** a point or range gesture receives Escape or loses the captured target, focus, geometry or host
- **THEN** the view restores the committed curve, consumes gesture Escape before transport, and leaves history and playback preparation unchanged by the cancelled edit
