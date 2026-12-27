## ADDED Requirements

### Requirement: Recover a saved delay edit after rack refusal

A failed saved delay installation due to native processor capacity SHALL preserve the last confirmed mix without automatic retry, and preserve the authored edit for Undo or a later Play.

#### Scenario: Refused request

- **WHEN** a controlled capacity failure prevents installing a restored processor
- **THEN** the acknowledged mix remains in control and an unrelated edit cannot install the refused effect

#### Scenario: Explicit retry

- **WHEN** the composer returns to the confirmed state then explicitly retries with capacity available
- **THEN** the new processor is confirmed once with the right project identity and controls
