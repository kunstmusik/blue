## ADDED Requirements

### Requirement: Apply matching four-channel Master Post gains

The desktop SHALL deliver eligible Master Post gains from the existing effect editor to a compatible ordinary four-channel performance.

#### Scenario: Complete and reverse an insertion

- **WHEN** a composer inserts a supported four-channel Master Post gain, undoes and redoes the edit
- **THEN** all four signals follow the committed values on the same pass
- **AND** a failed width check leaves the last confirmed audio intact and the project editable

#### Scenario: Correct a refused projection in place

- **WHEN** an incompatible fixed rack edit is refused before publication
- **THEN** Mixer remains visible with the correction and the next command available
- **AND** a late failure cannot overwrite a more recent deferred edit
