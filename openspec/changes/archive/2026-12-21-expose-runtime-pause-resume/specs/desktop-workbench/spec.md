## ADDED Requirements

### Requirement: Visible pause and resume

Blue SHALL expose Pause and Resume in the primary transport for the supported shared owner.

#### Scenario: Pause

- **WHEN** the confirmed playing session pauses
- **THEN** the displayed action and frozen position reflect the native transport

#### Scenario: Ownership

- **WHEN** a callback refers to a previous run
- **THEN** it cannot change the new transport
