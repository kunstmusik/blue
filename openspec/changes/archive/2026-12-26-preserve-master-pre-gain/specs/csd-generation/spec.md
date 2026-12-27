## ADDED Requirements

### Requirement: Stock Master Pre gain beside a fixed live Post rack

The fixed stereo Score companion SHALL preserve the original Master Pre gate and manual writer before the fader for a single enabled, qualified stereo gain. The dynamic routing companion MUST decline this shape.

#### Scenario: Retain a stock Pre gain

- **WHEN** the Pre gain has one matching manual knob, two direct multiplications and a compatible compiled writer and gate
- **THEN** the stock Pre call runs once before the fader and the live Post rack follows the fader
- **AND** a later Post update cannot adopt the compiled Pre owner

#### Scenario: Decline unsafe Pre processing

- **WHEN** the Pre entry is disabled, ambiguous, automated, nonlinear or outside the supported stereo profile
- **THEN** it cannot enable the fixed rack
- **AND** the ordinary renderer is unchanged
