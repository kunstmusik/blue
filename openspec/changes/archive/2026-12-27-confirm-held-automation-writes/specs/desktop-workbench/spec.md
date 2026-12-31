## ADDED Requirements

### Requirement: Confirmed effect automation handoff

The desktop SHALL distinguish control ownership in a running rack from eligibility to install a replacement. It MUST track a curve deletion and the subsequent held value independently.

#### Scenario: Assign a warm knob to automation

- **WHEN** a single automation edit assigns an existing supported Master Post knob
- **THEN** an earlier manual preview loses authority
- **AND** the loss of permission to replace that rack alone does not report that the accepted automation waits for Play

#### Scenario: Delete succeeds but holding a value fails

- **WHEN** the engine deletes a curve and then refuses the new held value
- **THEN** the pass does not claim a known level or let manual controls take over
- **AND** it cannot seed a repeat or reopen a protected path using an unconfirmed level
- **AND** a new explicit change can confirm the value without a duplicate deletion

#### Scenario: Reject release of automation

- **WHEN** Undo returns the project to manual control but the engine refuses removal of the installed curve
- **THEN** that curve stays authoritative in the engine and no manual preview or committed knob value is sent over it
- **AND** Blue reports deferred delivery

#### Scenario: Confirm a correction while muted

- **WHEN** a fixed unmute is waiting only for a refused gain and the corrected hold is acknowledged
- **THEN** the gain is applied before the pending unmute without waiting for an unrelated gesture
- **AND** an unconfirmed manual fallback or transient preview cannot qualify that opening or seed repeat

#### Scenario: Restore a competing preview

- **WHEN** an automation point correction succeeds while restoring a louder fader preview is still refused
- **THEN** a withheld opening remains closed until a successful restore of the committed level
- **AND** an active reroute around a muted bus or across a fader cannot bypass that protection
