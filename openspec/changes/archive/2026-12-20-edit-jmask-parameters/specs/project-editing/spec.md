## ADDED Requirements

### Requirement: Typed JMask controls

Blue SHALL edit typed JMask generators and modifiers as one validated history operation.

#### Scenario: Change

- **WHEN** a valid parameter edit commits
- **THEN** the edited field survives save and can be undone

#### Scenario: Reject

- **WHEN** a draft contains an invalid setting
- **THEN** no partial parameter edit reaches the project

#### Scenario: Growth beyond the XML budget

- **WHEN** a generator would exceed project XML depth or node limits
- **THEN** publication fails and the previous state and redo remain available
