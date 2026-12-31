## ADDED Requirements

### Requirement: Instrument-local UDO authoring

The portable document SHALL edit local UDOs on supported Generic and BSB assignments with stable owner and definition identities, guarded references and reversible publication.

#### Scenario: Copy an instrument

- **WHEN** a composer edits a UDO on a copied assignment and replays the edit
- **THEN** the source, other assignments and project UDOs retain their own definitions and compilation resolves the correct local calls

#### Scenario: Reject a mismatched key

- **WHEN** a caller supplies a stale document revision or another assignment’s definition key
- **THEN** the document, history and active snapshot remain unchanged
