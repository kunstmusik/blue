## ADDED Requirements

### Requirement: One mixed Clip publication

The host SHALL publish instrument events and authorized recordings together, binding private recording paths only to prepared reader events.

#### Scenario: Missing resource

- **WHEN** an audio grant, recording, valid binding or negotiated capacity is missing
- **THEN** no subset of the scene starts

#### Scenario: Partially cancelled reservation

- **WHEN** the composer cancels a launch member before Ready and a recording subsequently becomes unavailable
- **THEN** remaining Stops can still take effect but a remaining launch still requires valid recordings and a current grant
