## ADDED Requirements

### Requirement: Two fixed Pre Sends on one source

Negotiated stereo routing SHALL admit up to two unautomated fixed Pre Sends per otherwise qualified source and retain separate stable tokens for those Sends and parallel Post Sends.

#### Scenario: Reorder and edit two siblings

- **WHEN** two Sends occupy the same source Pre site and the composer changes their order and edits one amount
- **THEN** both contributions still sample before the fader and only the edited token changes amount
- **AND** undo restores the original contribution

#### Scenario: Reject an unsupported Pre chain

- **WHEN** a source starts with three Pre Sends, an automated Pre Send or a return with a Pre Send
- **THEN** that project retains ordinary playback without negotiating the route

#### Scenario: Recalculate solo gates for a missing owner

- **WHEN** a projected change has no native receipt and the Send loses its original site
- **THEN** delivery can resolve the missing owner from confirmed state and calculate the solo paths of the resolved graph
- **AND** a changed delivery base cannot silently replace an already checked result
