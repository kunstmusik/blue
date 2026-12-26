## MODIFIED Requirements

### Requirement: Cumulative authoring comparison

Blue SHALL compare the same authoring workflow against Electron with per-step results. The desktop comparison SHALL include one continuous project created through the controls from Welcome, with no imported project, injected edits or hand-authored XML in the interaction path.

#### Scenario: Evidence boundaries

- **WHEN** a typed action substitutes for an interaction
- **THEN** the result records that limitation and keeps the unmatched step open

#### Scenario: Render

- **WHEN** playback and rendering are measured
- **THEN** the evidence distinguishes output bytes from audible or physical checks

#### Scenario: Compose and revise from Welcome

- **WHEN** the composer starts a new project, adds instruments, groups and layers, enters distinct notes in a PianoRoll inside a nested PolyObject, creates a sibling PatternObject, changes tempo and meter and reorders a group and layer
- **THEN** the intended assignments, nesting, order, notes, steps and timing are retained
- **AND** undoing and redoing a note edit and a layer edit independently restores their corresponding states and preserves the edited targets

#### Scenario: Return to the saved composition

- **WHEN** the composer saves that project, makes a further edit, undoes it to clean, closes the project and reopens the saved file
- **THEN** the reopened project is clean with the same authored order, targets, maps and generated events
- **AND** the evidence identifies simulated input, picker substitutions, native interactions and blocked steps separately for each application

#### Scenario: Choose a placement time behavior or time format

- **WHEN** a composer opens an enabled time choice by clicking its label, center or chevron
- **THEN** the same named selector opens across the displayed field
- **AND** Escape dismisses it without an edit and a disabled control does not accept a choice
