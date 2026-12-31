## ADDED Requirements

### Requirement: Dispatch an eligible cold insert at its authored site

The dynamic Score companion SHALL execute each admitted new unbound stereo insert exactly once at its authored strip, tap and chain position. The companion SHALL preserve Send order and signal separation and MUST NOT approximate effects with unsupported writers, dependencies or formats.

#### Scenario: Insert before and after a Send

- **WHEN** an eligible insert is created or moved relative to a Send in an admitted chain
- **THEN** the Send receives the signal at its own position and the main path uses the requested order
- **AND** the fixed and saved CSD retain their ordinary behavior
