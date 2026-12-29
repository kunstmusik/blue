## ADDED Requirements

### Requirement: Use Code Repository in Live Code

Blue SHALL use Code Repository in Live Code.

#### Scenario: Use the scoped workspace command

- **WHEN** the relevant editor or settings is active
- **THEN** apply the scoped behavior. When the composer invokes Code Repository from the editable Live Code buffer, offer capture of the selected text and scoped insertion. A stale or canceled insertion SHALL leave the draft unchanged.
