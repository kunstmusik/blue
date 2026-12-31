## ADDED Requirements

### Requirement: Preserve independent Mixer switches and levels across inserted gain curve edits

During ordinary Score playback the host SHALL allow a qualified curve replacement on the same confirmed inserted gain after a separately controlled mute or compiled level change. The update SHALL preserve the current graph, switch owners, processor lifetime and independently controlled values. This SHALL NOT relax the initial paste or authorize a manual writer.

#### Scenario: Edit under mute and reopen

- **WHEN** a composer mutes a source, edits the confirmed gain curve, then unmutes it
- **THEN** curve replacement leaves the source muted until the explicit reopening
- **AND** the restored audio follows the acknowledged curve on the original clock at the current fader level

#### Scenario: A rejected update cannot release a switch

- **WHEN** an edit changes another routing dependency or the engine refuses the curve
- **THEN** the host retains the prior confirmed writer and switches
- **AND** a later switch cannot claim a rejected curve as sounding
