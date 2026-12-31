## ADDED Requirements

### Requirement: Apply an instrument after compatible Clip edits

The compiler SHALL permit an eligible shared body change after a compatible event-only edit to a looping Clip without granting new scheduling or assignment authority.

#### Scenario: Edit a Clip before applying source

- **WHEN** a looping Clip’s pitch changes through project history, the revised Clip is published and the same project supplies a new body
- **THEN** the next attack uses the refreshed pitch and selected body while the already sounding attack retains its source

#### Scenario: Change the target contract

- **WHEN** the refreshed Clip refers to a different owner, loses a required p-field or cannot preserve fractional addressing
- **THEN** the previous admission does not authorize a replacement against that Clip
