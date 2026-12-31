## ADDED Requirements

### Requirement: Run-local dynamic Mixer routing identities

A qualified companion SHALL execute the current native Send order at each tap and support fresh return slots independently of the authored strip order. It MUST preserve compiled ingress and Master processing.

#### Scenario: Add a bus during a held note

- **WHEN** an eligible projection introduces a return and adds independent Sends across taps
- **THEN** each enabled path contributes once in the native schedule and disabled paths remain silent
- **AND** the original source and Master keep their compiled slots and an ordinary render uses the saved graph

#### Scenario: Remove and restore a writer

- **WHEN** a confirmed owner disappears and its authored key returns through Undo
- **THEN** the restored owner receives a new incarnation while continuous owners keep theirs
- **AND** ambiguous aliases, unsupported processors, invalid destinations, capacity overflow and feedback including disabled edges cannot claim a route
