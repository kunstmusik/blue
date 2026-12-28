## ADDED Requirements

### Requirement: Reconcile an unknown selector publication through the owning session

The serial Mixer host SHALL confirm a selector and gain update after an unknown publication outcome only from an exact matching applied routing snapshot, without repeating a mutation.

#### Scenario: Observe a matching adoption

- **WHEN** the session observes an exact adoption of the prepared selector and gain after publication returns an unknown outcome
- **THEN** the new controls belong to the acknowledged revision and stale handles cannot write to it
- **AND** neither the control writes nor the publication are repeated

#### Scenario: Reject conflicting evidence

- **WHEN** an unknown publication is followed by a conflicting snapshot
- **THEN** the session cannot report confirmation or grant the proposed controls authority
