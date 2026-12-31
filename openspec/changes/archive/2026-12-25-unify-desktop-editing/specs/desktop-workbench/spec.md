## ADDED Requirements

### Requirement: Predictable desktop editing and history

The workbench SHALL expose a single Undo and Redo pair for the focused context, preserve independent local input history and publish an explicit multi-buffer Apply as a single reversible change.

#### Scenario: Rejected compound change

- **WHEN** the last pending Track buffer fails validation
- **THEN** the prior document, revision, undo and redo entries and all drafts remain available

#### Scenario: Project and text history

- **WHEN** a user invokes the standard history shortcut with Score focus
- **THEN** exactly one project entry moves in the requested direction in the owning window
- **AND** invoking it inside a local input cannot consume an unrelated project entry

#### Scenario: Pending text and playback

- **WHEN** Play is requested with edited shared text
- **THEN** valid text is applied before playback and incomplete or invalid text remains recoverable with feedback

### Requirement: Consistent Score editing surfaces

The desktop SHALL distinguish touching Score objects from overlaps, maintain visible edited state across platforms and use consistent editor splitter affordances.

#### Scenario: Fractional spacing

- **WHEN** full-width objects touch at an authored beat
- **THEN** they can reuse a lane even at fractional spacing and minimum-width markers still avoid collisions

#### Scenario: Internal editor resize

- **WHEN** the user focuses a split between editor panes
- **THEN** the resize affordance is visible and keyboard adjustment respects the editor limits

#### Scenario: Fresh Score without a selected phrase

- **WHEN** the initial or reset layout has no GenericScore target
- **THEN** the bottom edge shows the Mixer and Output rail without an additional collapsed editor strip
- **AND** the Score Object Editor can reopen in its remembered area when requested
