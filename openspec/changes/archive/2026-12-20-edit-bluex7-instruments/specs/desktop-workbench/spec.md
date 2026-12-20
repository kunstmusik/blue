## ADDED Requirements

### Requirement: BlueX7 instrument editor

Orchestra SHALL present the selected BlueX7 voice with operator and common controls, post-processing and a SysEx chooser.

#### Scenario: Review an import

- **WHEN** a composer chooses a supported single voice or bank
- **THEN** the requested voice is identified before applying it and cancellation leaves the instrument unchanged

#### Scenario: Protect delayed input

- **WHEN** the target changes during a review
- **THEN** the reply cannot change another assignment
