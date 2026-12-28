## ADDED Requirements

### Requirement: Read an inserted automated gain at the stock Score boundary

For a qualified prepared gain with a staged linear definition already installed on the stock Score seconds clock, the native Mixer SHALL use the current curve value on its first adopted processing block and advance with the same clock.

#### Scenario: Start a gain partway through a ramp

- **WHEN** the engine adopts the new processor while the ordinary Score is running
- **THEN** stereo output from that block onward follows the intended gain, with direct admission in the two native fixtures
- **AND** a competing manual write cannot change the automated value

#### Scenario: Cancel before publication

- **WHEN** a prepared processor is cancelled and its staged definition withdrawn before publication
- **THEN** the existing output remains active and the cancelled processor cannot become audible
