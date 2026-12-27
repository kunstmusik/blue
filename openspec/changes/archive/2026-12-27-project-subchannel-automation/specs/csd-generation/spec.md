## ADDED Requirements

### Requirement: Project automation for new Subchannels on the Score clock

The model SHALL project eligible newly added Subchannel level and Balance automation on the original Score clock. Independently assigned controls SHALL coexist without acquiring each other's writers or authorizing a topology change.

#### Scenario: Independent domains on one slot

- **WHEN** a new Subchannel has an automated level and a Balance curve while a Send is automated
- **THEN** each individual edit projects the correct values for its parameter with the original render offset, and releasing one leaves the other curves intact

#### Scenario: Decline a stale or incompatible curve

- **WHEN** an owner was replaced, Balance is unavailable, the parameter belongs to a compiled channel or the range or control kind differs
- **THEN** the projection cannot redirect the curve or weaken the manual and routing guards
