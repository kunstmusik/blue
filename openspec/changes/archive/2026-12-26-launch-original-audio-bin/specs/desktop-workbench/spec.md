## ADDED Requirements

### Requirement: Audio bin launch from Clips

Player SHALL route an eligible one-shot through the existing launcher and preserve the current transport on failed admission.

#### Scenario: Denied media

- **WHEN** the user launches without a grant or the engine lacks the reader capability
- **THEN** a diagnostic identifies the failure and no second player starts
