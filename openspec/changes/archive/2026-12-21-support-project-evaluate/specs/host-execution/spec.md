## ADDED Requirements

### Requirement: Evaluation on a managed Project Audio session

Blue SHALL send a bounded orchestra or score evaluation only over an installed capable Project Audio connection.

#### Scenario: Current generation

- **WHEN** an explicit evaluation is accepted by the installed owner
- **THEN** a matching receipt identifies whether the code was evaluated or submitted

#### Scenario: Unknown outcome

- **WHEN** a submitted request loses its acknowledgement
- **THEN** the caller sees an uncertain result and no automatic retry occurs

#### Scenario: Unsupported engine

- **WHEN** the active connection lacks the required capability
- **THEN** the operation fails without switching runtimes
