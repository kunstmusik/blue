## ADDED Requirements

### Requirement: Place a retained processor in the dynamic route

A dynamic companion with an eligible startup delay SHALL keep that processor's private history and execute the retained processor exactly once at its current supported location.

#### Scenario: Move across a Send

- **WHEN** a running delay moves from the Master to a source or eligible Subchannel and then across a Send
- **THEN** the Send signal respects the authored order, including disabled entries
- **AND** the same processor token and state follow the move without duplicate execution

#### Scenario: Protect unsupported DSP

- **WHEN** the proposed definition, writer, tap or target is unsupported
- **THEN** the candidate is rejected with no approximate substitution and ordinary generation remains intact
