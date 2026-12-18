## ADDED Requirements

### Requirement: Project transport and playback position

The desktop SHALL expose play, stop, rewind, marker navigation, loop and follow for editable projects. It MUST distinguish the project clock from process lifetime and keep the controls usable through app zoom.

#### Scenario: Audition a range

- **WHEN** a user plays a committed passage
- **THEN** the toolbar shows position in beats and time and identifies the selected interval
- **AND** the root playhead follows reported Csound progress from the render start through project tempo changes, with optional horizontal follow

#### Scenario: Navigate the score

- **WHEN** a user selects a previous or next marker or rewinds
- **THEN** the render start moves to the corresponding cue or score boundary and rewind clears the range end
- **AND** toggling Follow alone leaves project history unchanged

#### Scenario: Loop and stop

- **WHEN** a looped performance finishes successfully with positive audio progress
- **THEN** the player repeats the same generated snapshot until stopped, invalidated or failed
- **AND** stopping during generation or performance prevents any late restart

#### Scenario: Missing progress

- **WHEN** the engine supplies no progress or fails
- **THEN** the desktop does not invent elapsed audio or start a retry loop and the outcome remains inspectable
