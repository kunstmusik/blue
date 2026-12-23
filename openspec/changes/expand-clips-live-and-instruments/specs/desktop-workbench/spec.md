## ADDED Requirements

### Requirement: Live controls during Clips playback

Instrument and mixer control edits SHALL be heard while clips play and MUST NOT end the performance.

#### Scenario: Turn a knob on a looping clip

- **WHEN** a user turns an instrument knob or a fader while a clip loops
- **THEN** the change is heard, and undo and redo are heard the same way

#### Scenario: Launch after an edit

- **WHEN** another clip or scene is launched after a control edit
- **THEN** it starts with the edited value

#### Scenario: Undeliverable value

- **WHEN** a control edit cannot reach the running session
- **THEN** playback continues, the edit is saved and a notice says that it is heard on the next Play
