## ADDED Requirements

### Requirement: Machine editing and private automation

The desktop SHALL support creation and editing of Machine placements and their private automation through project history.

#### Scenario: Edit one of two Machines

- **WHEN** two placements use the same parameter ID and one line changes
- **THEN** only the selected private line changes and undo restores the original points

#### Scenario: Preserve inactive content

- **WHEN** a valid output change hides a score or instrument
- **THEN** switching back preserves its saved values

#### Scenario: Reject invalid data

- **WHEN** a control or output combination conflicts with the Machine contract
- **THEN** report the problem without publishing a partial change
