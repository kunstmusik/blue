## ADDED Requirements

### Requirement: Coordinated project close and quit

Blue SHALL resolve dirty project close using Save, Don't Save or Cancel. It MUST reuse draft validation and save checks and MUST address each owning project at most once per Quit pass.

#### Scenario: Saving before close

- **WHEN** Save is selected for a dirty project
- **THEN** the project closes only after successful publication, using Save As when untitled or recovered
- **AND** cancellation, invalid edits, competing writes and stale answers leave unresolved work available

#### Scenario: Sequential quit

- **WHEN** Quit reaches multiple projects including detached editors
- **THEN** Blue focuses each owner in turn and waits for its decision and any save before continuing
- **AND** cancellation or rejection stops the pass without closing the unresolved owners

#### Scenario: Last project

- **WHEN** File → Close Project succeeds on the last project
- **THEN** Blue stays open on Welcome
- **AND** Close Window and Quit retain normal last-window shutdown
