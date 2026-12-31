## ADDED Requirements

### Requirement: Apply individual instruments during Clip playback

The desktop SHALL let a user explicitly apply an eligible selected shared instrument independently of other edited instruments and the Mixer strip order.

#### Scenario: Independent edits

- **WHEN** two committed bodies differ from their sounding versions and one is applied
- **THEN** the selected target alone becomes current and the other continues to indicate a pending change

#### Scenario: History and replay

- **WHEN** a body is reverted, rejected or rolled back
- **THEN** its status and powered replay decision use the actual sounding source and preserve unrelated pending work
