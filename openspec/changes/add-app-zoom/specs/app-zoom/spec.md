## ADDED Requirements

### Requirement: Accessible application commands

Blue SHALL provide View after Edit and before Project when present, with Zoom In, Zoom Out and Actual Size in that order. Menu commands and displayed application-local shortcuts SHALL perform identical actions using Command on macOS and Control elsewhere with +, - and 0 respectively. Blue SHALL support exactly 50% through 300% in ten percentage point increments with 100% as default.

#### Scenario: Focused input and reset

- **WHEN** a user presses Zoom In at 100% with a text field focused
- **THEN** the scale becomes 110% once without editing text or moving focus
- **AND** Actual Size restores 100% in one action

#### Scenario: Boundaries

- **WHEN** Zoom Out at 50% or Zoom In at 300% is invoked
- **THEN** the command has no effect and causes no preference write

### Requirement: Durable application preference

Blue SHALL immediately request persistence of every changed value including reset, restore the latest saved valid percentage before first content display and use 100% for missing, malformed, out-of-range or off-step values.

#### Scenario: Rapid changes and restart

- **WHEN** the user selects several levels then Actual Size and restarts after successful saves
- **THEN** the first visible content uses 100% regardless of earlier save requests

#### Scenario: Storage unavailable

- **WHEN** a save fails after selecting 150%
- **THEN** 150% remains active and subsequent commands and save attempts remain available

### Requirement: Coherent and usable geometry

All current and future Blue content windows SHALL apply one scale to text, icons, controls, panels, editors and rendered dialogs. Existing visible windows SHALL update within 250 ms under normal desktop load. Essential actions and reset MUST remain keyboard reachable at every supported level.

#### Scenario: Reflow and propagation

- **WHEN** zoom changes with multiple windows open and another window opens afterward
- **THEN** existing windows reflow and the new window starts at the selected scale
- **AND** after further frames and theme changes the scale persists and pointer targets match painted bounds

#### Scenario: Constrained window

- **WHEN** content exceeds available space at 300%
- **THEN** users can reach essential actions through keyboard navigation, scrolling, resizing or overflow without reducing zoom
- **AND** focused controls remain visible when reached

### Requirement: Independent state

App zoom SHALL remain independent of project content, undo history, project selection, layout reset, dock maximization, host geometry, OS display scaling and code editor, piano roll or timeline magnification.

#### Scenario: Independent local magnification

- **WHEN** app zoom changes and resets with custom editor and timeline settings
- **THEN** local values remain unchanged, no project edit is recorded and baseline geometry returns without cumulative drift

#### Scenario: Workspace changes

- **WHEN** the user switches projects, resets layout or moves between displays
- **THEN** the application retains its selected percentage without changing native display settings
