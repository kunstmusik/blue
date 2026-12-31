## MODIFIED Requirements

### Requirement: Reopen independent shared routing curves

The shared Mixer SHALL establish all supported saved routing controls at the current beat before the first audible block and preserve their separate target ownership.

#### Scenario: Reopen assigned controls

- **WHEN** a project contains eligible paired Send curves distinct from their manual fallbacks
- **THEN** every assignment is installed before launch and follows the shared clock through transport changes

#### Scenario: Release one curve

- **WHEN** one target returns to manual control
- **THEN** the remaining curves keep their identities and playback values and Undo reinstates the removed assignment

#### Scenario: Invalid admission

- **WHEN** one binding is missing or belongs to another generation
- **THEN** a partial graph cannot begin performing with manual values substituted for required automation

#### Scenario: Reopen one manual and one assigned Send

- **WHEN** two eligible enabled source Sends feed the same empty Subchannel and exactly one retains its assignment after saving and reopening
- **THEN** the launcher SHALL verify both receipts in route order before sounding, apply the assigned curve at its own tap from the first block and leave the other amount independently manual
- **AND** restoring the released assignment SHALL preserve its peer and restore both writers on the next eligible launch

#### Scenario: Edit and undo the manual amount on held Clips

- **WHEN** a composer edits and then undoes the manual amount on a reopened mixed pair while both Clips sound and the assigned curve has reached its final value
- **THEN** for either manual tap each stereo frame SHALL retain the previous mix until the confirmed adoption frame and carry the newly authored mix from that frame
- **AND** the assigned tap, Subchannel and Master contributions SHALL remain intact without restarting either Clip
