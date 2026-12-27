## ADDED Requirements

### Requirement: Observe shared Mixer additions

The shared host SHALL retain the original compiled meter manifest while observing new Subchannel slots from the same meter stream. It MUST check strip identity and incarnation against confirmed routing and retire stale samples.

#### Scenario: Extra readings

- **WHEN** an old or malformed Subchannel observation arrives for a previously used slot
- **THEN** its levels cannot appear on the replacement and valid original strip observations are retained when independently readable
