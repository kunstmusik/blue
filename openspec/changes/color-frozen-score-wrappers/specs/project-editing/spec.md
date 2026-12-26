## ADDED Requirements

### Requirement: Apply row color to a Frozen wrapper

The layer color action SHALL include the outer Frozen color without modifying the saved original or audio asset.

#### Scenario: Frozen wrapper color

- **WHEN** a clicked row contains a differing Frozen wrapper and ordinary sibling
- **THEN** one undoable edit applies the normalized layer color to both outer items only

#### Scenario: Untouched original

- **WHEN** the edited wrapper is unfrozen after saving and reopening
- **THEN** the original has its authored color and contents

#### Scenario: Atomic refusal

- **WHEN** the last differing item is still unsupported
- **THEN** no earlier wrapper changes and redo remains available
