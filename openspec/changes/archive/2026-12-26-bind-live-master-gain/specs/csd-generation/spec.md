## ADDED Requirements

### Requirement: Manual gain in a live Master Post rack

A negotiated stereo Master Post companion SHALL retain the compiled manual writer for each qualified enabled startup effect with one matching knob and direct stereo gain multiplication. The stock playback and disk renderers SHALL remain unchanged.

#### Scenario: Preserve the scalar writer

- **WHEN** a qualifying effect is admitted with fixed or routed playback
- **THEN** both respective input lanes read the matching compiled control channel
- **AND** moving the knob does not create a different rack owner

#### Scenario: Decline an unsafe gain

- **WHEN** the startup writer is missing, ambiguous, locked or incompatible, or the code exceeds the qualified grammar
- **THEN** that startup cannot use the negotiated rack
- **AND** the ordinary playback plan remains available
