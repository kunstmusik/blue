## ADDED Requirements

### Requirement: Project effect windows

The Mixer SHALL open at most one native performance interface per project effect and publish its controls through revision-bound project history.

#### Scenario: Control same-name effects independently

- **WHEN** the user opens two Gain effects and changes one
- **THEN** the selected effect alone changes and reopening an existing interface focuses the original frame

#### Scenario: Handle missing targets

- **WHEN** the insert disappears or its project closes
- **THEN** the old window cannot publish changes to another effect and a restored entry can be reopened
