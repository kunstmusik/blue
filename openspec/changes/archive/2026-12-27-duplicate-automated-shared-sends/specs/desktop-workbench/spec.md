## ADDED Requirements

### Requirement: Duplicate a Send during shared automation

During supported shared playback the Mixer SHALL allow a confirmed Send with an active curve to be duplicated as a separate manual Send with the stored amount. Adjusting the copy SHALL leave the original assignment and playback intact.

#### Scenario: Edit the manual copy

- **WHEN** an automated Send is duplicated and the new amount is changed, undone and redone
- **THEN** only the copy changes its manual amount and the original keeps sounding according to its own curve without restarting the voice

#### Scenario: Change the original curve

- **WHEN** the original's automation value changes while the copy remains manual
- **THEN** both contributions remain independently audible and the copy keeps its own parameter identity and manual setting
