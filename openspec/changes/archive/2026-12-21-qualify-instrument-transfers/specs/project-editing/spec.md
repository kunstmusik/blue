## ADDED Requirements

### Requirement: Specialized instrument editing and library round trips

Blue SHALL verify Generic, BlueSynthBuilder, BlueX7, Python and JavaScript instruments through their respective editing and resource transfer paths.

#### Scenario: Independent paste

- **WHEN** a rich resource transfers to another owner
- **THEN** the source stays unchanged and copied identities and references remain valid

#### Scenario: Rejected transfer

- **WHEN** a destination constraint fails
- **THEN** the arrangement and prior history remain recoverable
