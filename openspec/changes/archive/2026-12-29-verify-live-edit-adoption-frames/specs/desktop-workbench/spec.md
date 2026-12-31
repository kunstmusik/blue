## MODIFIED Requirements

### Requirement: Clip edits during playback

A clip edit, undo or redo SHALL be heard while clips play, without stopping them. A loop MUST change only at its repeat.

#### Scenario: Edit a looping clip

- **WHEN** a user edits the notes or length of a clip while it loops
- **THEN** the current repeat finishes as it was, the next one plays the edited version in time and other Tracks are unaffected

#### Scenario: Launch after an edit

- **WHEN** a clip was edited or added while others play and the user launches it
- **THEN** the current version of the clip starts

#### Scenario: One-shot

- **WHEN** a user edits a one-shot clip while it sounds
- **THEN** it finishes as it began and the next launch plays the edited version

#### Scenario: A clip that cannot be updated

- **WHEN** an edited clip cannot be prepared, needs a script or uses something that the running pass does not have
- **THEN** its last version keeps playing, other edited clips are updated and a notice names the clip

#### Scenario: Stop during an update

- **WHEN** the user stops, replaces the project or starts another session while an edit is being prepared
- **THEN** the late result changes nothing

#### Scenario: First repeat after an accepted pitch edit

- **WHEN** the active launcher accepts a new pitch before the first repeat of a block-aligned loop while a second Track and an edited one-shot are still sounding
- **THEN** the loop SHALL switch at the repeat frame on its original activation clock
- **AND** the other Track and the already sounding one-shot SHALL continue their previous waveforms across that frame
