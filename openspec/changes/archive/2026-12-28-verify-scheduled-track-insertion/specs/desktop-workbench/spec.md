## ADDED Requirements

### Requirement: Keep scheduled Track audio during deferred processor changes

A scheduled Track that cannot switch processor and panning together SHALL keep its confirmed audio through an unsupported insertion and allow the composer to reverse it or replay the edited project.

#### Scenario: Paste a stereo gain on a scheduled mono Track

- **WHEN** the composer pastes a stereo processor on a scheduled mono Track without a live handoff
- **THEN** the desktop identifies the pending change while the old mono image continues
- **AND** Undo restores the previous project state and replay with the effect uses the processed stereo image
