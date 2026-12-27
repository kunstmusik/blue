## ADDED Requirements

### Requirement: Edit fresh Balance during playback

The workbench SHALL use the current committed Balance value for cancellation and the current owner for preview and history.

#### Scenario: Drag and restore a Subchannel

- **WHEN** the composer drags Balance, cancels, commits another value and undoes that edit
- **THEN** previews and commits follow the same sounding Subchannel and a cancelled gesture leaves no history entry
- **AND** unsupported fresh Stereo or Dual Pan targets wait for replay
