## ADDED Requirements

### Requirement: Preserve four lanes in ordinary live routing

The ordinary routing companion SHALL retain the compiled output width for eligible dry four-channel playback.

#### Scenario: Adopt and reverse a four-channel change

- **WHEN** the engine applies a qualified Mixer change and its reversal in an ordinary four-channel Score
- **THEN** each lane retains its signal order and the original gate and meter boundaries with the Mixer performing last

#### Scenario: Withhold unqualified processing

- **WHEN** the layout or processor width cannot be represented by the selected profile
- **THEN** admission refuses it without silently substituting a stereo companion or changing the running graph
