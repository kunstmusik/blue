## ADDED Requirements

### Requirement: Mixer pan presentation

The desktop SHALL expose the project’s panning settings and show the applicable signed pan or balance display and controls above each level section.

#### Scenario: Stereo and mono strips

- **WHEN** the user enables panning on a project with a confirmed mono clip track and stereo sources
- **THEN** the mono strip has one Pan control. Stereo strips offer Balance, Stereo Pan with position and width, and Dual Pan with separate left and right values

#### Scenario: Late media metadata

- **WHEN** the project, track inputs or relevant effects change while a layout request is outstanding
- **THEN** a late reply cannot reclassify a different strip, publish a gesture or revive a stale render

#### Scenario: One reversible movement

- **WHEN** a user changes a manual pan control with pointer or keyboard
- **THEN** the preview remains local until acceptance. Cancellation restores the original value, and disabling panning hides controls without losing data
