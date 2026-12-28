## MODIFIED Requirements

### Requirement: Two fixed Pre Sends on one source

Negotiated stereo routing SHALL admit up to two unautomated fixed Pre Sends per otherwise qualified source and retain separate stable tokens for those Sends and parallel Post Sends.

#### Scenario: Reorder and edit two siblings

- **WHEN** two Sends occupy the same source Pre site and the composer changes their order and edits one amount
- **THEN** both contributions still sample before the fader and only the edited token changes amount
- **AND** undo restores the original contribution

#### Scenario: Reject an unsupported Pre chain

- **WHEN** a source starts with three Pre Sends, an automated Pre Send or a Subchannel with a Pre Send
- **THEN** the fixed profile declines negotiation and ordinary playback remains available

#### Scenario: Select independent Subchannels

- **WHEN** a qualified processor-free Score has multiple Subchannels whose main outputs all feed Master
- **THEN** the desktop requests ordered routing for its manual Sends and preserves ordinary playback on capability refusal
- **AND** cascaded main outputs keep the existing startup policy

#### Scenario: Reopen an ordered Subchannel Send

- **WHEN** an otherwise qualified ordinary stereo Score without processors or panning reopens a saved Subchannel with one manual Pre Send to a second Subchannel and both main outputs to Master
- **THEN** the ordered profile can negotiate those Sends with their original gates and positions, including an outgoing Post Send
- **AND** this does not authorize a third source Pre Send, automation or a change to shared startup

#### Scenario: Recalculate solo gates for a missing owner

- **WHEN** a projected change has no native receipt and the Send loses its original site
- **THEN** delivery can resolve the missing owner from confirmed state and calculate the solo paths of the resolved graph
- **AND** a changed delivery base cannot silently replace an already checked result
