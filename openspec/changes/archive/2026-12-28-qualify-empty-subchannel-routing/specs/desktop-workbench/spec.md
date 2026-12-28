## ADDED Requirements

### Requirement: Preserve ordered Mixer eligibility with an unused Subchannel

The desktop SHALL try the ordered Mixer when an otherwise qualified empty ordinary Score layout contains a single unused Subchannel and all non-Master outputs feed Master directly.

#### Scenario: Paste with an empty parallel strip

- **WHEN** the user plays the qualified project and pastes a supported private filter on Master Post
- **THEN** only the confirmed placement affects the mix and Undo restores the dry output while retaining the Subchannel
- **AND** the existing admission checks and fallback remain in force
