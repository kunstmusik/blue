## ADDED Requirements

### Requirement: Respect the running fader when moving a Send

The desktop SHALL preserve the identity of a supported Send while changing which side of the fader it samples during playback.

#### Scenario: Move across a non-unity fader and reverse the edit

- **WHEN** the composer moves a running Send from Pre to Post and uses Undo and Redo
- **THEN** the same playback pass follows the selected tap in both channels through each edit
- **AND** the move and its reversal preserve the Send and unrelated Mixer state
