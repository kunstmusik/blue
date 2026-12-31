## ADDED Requirements

### Requirement: Blue Live authoring and trigger preparation

The project SHALL apply validated Live edits through history and prepare immutable revision-bound note batches for supported cells.

#### Scenario: Paste an authored score

- **WHEN** a copied GenericScore is pasted into an empty slot
- **THEN** it receives a new ID and no enabled or trigger bindings

#### Scenario: Prepare a performance

- **WHEN** a requested cell is incompatible with the installed voice profile
- **THEN** preparation rejects the entire batch without publishing notes
