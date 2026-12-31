## ADDED Requirements

### Requirement: Parked live input for incompatible Scores

On explicit Power, the desktop SHALL offer managed live input for a supported project orchestra when the Score cannot join its shared scheduler.

#### Scenario: Powered orchestra without Score

- **WHEN** Power is requested and the project needs ordinary Score playback
- **THEN** the compatible live graph starts with the enabled instruments and helpers, the Score and Clips remain stopped, and installed numeric targets can receive input

#### Scenario: Failed live graph preparation

- **WHEN** the fallback graph cannot be compiled or the engine cannot admit it
- **THEN** the desktop reports the failure and does not expose ready input

#### Scenario: Play after an idle session

- **WHEN** the user plays a Virtual Keyboard note after the project's finite render tail has elapsed
- **THEN** the powered mixer and always-on helpers still process the note

#### Scenario: Overlapping numeric MIDI notes

- **WHEN** the user holds two different keys on the same numeric instrument
- **THEN** the two notes have distinct Csound identities and releasing either key leaves the other voice active
