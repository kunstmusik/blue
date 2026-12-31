## ADDED Requirements

### Requirement: Prepare a retained delay on a saved Subchannel

The portable model SHALL prepare the qualified manual Subchannel Pre stereo delay as a single retained processor for a shared routing session.

#### Scenario: Plan the saved delay

- **WHEN** an eligible project with one manual Send feeding a saved Subchannel Pre delay is reopened and prepared
- **THEN** the routed CSD binds the original delay once on its own strip, and preserves the terminal Master and other source writers

#### Scenario: Retarget or reject

- **WHEN** a later proposal changes the incoming Send or substitutes an unqualified processor
- **THEN** a valid destination change preserves the delay’s identity and an unsupported processor cannot borrow that identity
