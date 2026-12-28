## ADDED Requirements

### Requirement: Prepare and resume a delay on an initially silent Subchannel

During eligible ordinary Score playback the Mixer SHALL let the composer duplicate an initially bypassed stereo delay on an unfed Subchannel and activate the copy before adding a manual source Send. The Mixer SHALL retain that processor and its feedback through subsequent bypass and resumption.

#### Scenario: Prepare a disabled copy

- **WHEN** a composer duplicates the disabled delay and enables only the new copy
- **THEN** the duplicate has independent identity and its initial disabled placement leaves audio unchanged with only the source trim installed
- **AND** activation preserves the direct signal while the original remains disabled and the Subchannel receives no input

#### Scenario: Admit the first Send

- **WHEN** the composer adds the first Pre or Post Send after the source trim
- **THEN** the selected tap feeds the Subchannel from its adoption block with the expected Send ramp and fader gains
- **AND** the delay processes the first arriving sample and contributes its echo 40 ms later without restarting the Score

#### Scenario: Bypass and resume the sounding copy

- **WHEN** the composer bypasses and re-enables the copy after at least three echo taps, allowing each transition to settle
- **THEN** the installed copy keeps its key while its wet output fades out and its processing pauses after the final fade block
- **AND** enabling it fades in the retained feedback, preserving the direct path, Send and same Score run through the final release tail

#### Scenario: Revisit the prepared chain after playback

- **WHEN** the composer uses Undo back to the saved state, Redo, Save and reopen
- **THEN** history restores the original and duplicate identities in the open document, returning to the savepoint clears dirty state and reopening preserves the disabled original before the enabled copy, the manual Send destination and the generated disk content
