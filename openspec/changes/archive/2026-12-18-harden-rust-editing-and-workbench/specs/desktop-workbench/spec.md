## ADDED Requirements

### Requirement: Responsive workbench updates

The workbench MUST publish recent-list mutations without waiting for the file lock or a disk flush on the UI thread. The writer SHALL preserve the order of accepted changes, merge other writers under the lock and finish pending work on normal shutdown. A failed recent update MUST leave project saves independent. Rendering SHALL consume prepared output and respect focus, zoom, window ownership and active menu state.

#### Scenario: Rapid changes under lock contention

- **WHEN** several successful opens or saves occur while the recent-list lock is busy
- **THEN** the in-memory order updates immediately and the background writer handles contention without delaying the UI

#### Scenario: Repeated frames and window transitions

- **WHEN** output is unchanged during playback or focus transfers to another window
- **THEN** rendering can reuse the previous output and a detached view cannot overwrite the active menu state
