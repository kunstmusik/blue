## ADDED Requirements

### Requirement: Hear ordinary Score stereo panner changes

A qualified ordinary stereo Score pass SHALL apply Balance, Stereo Pan and Dual Pan mode, manual lane values, pan law and off-center boost through confirmed writes to the compiled owner. Shared and negotiated profiles MUST NOT inherit this permission.

#### Scenario: Adjust a held stereo signal

- **WHEN** the composer previews a position, cancels, switches mode, commits a width or side edit and uses undo or redo
- **THEN** both input signals follow their respective stereo gains and preserve phase in the same playing pass
- **AND** cancellation restores the prior value without a project history step

#### Scenario: Protect unconfirmed settings

- **WHEN** the engine declines a pan setting that may reduce gain
- **THEN** the confirmed setting remains in effect for playback and repeat, and a waiting gate opening cannot overtake the correction

#### Scenario: Preserve unsupported owners

- **WHEN** the compiled panner set is absent, exceeds capacity or does not include the edited strip
- **THEN** the setting waits for the next Play without stopping playback or writing to a different owner

#### Scenario: Protect the private panner controls

- **WHEN** a host call submits an invalid setting or an automation for a private mode, law or boost channel
- **THEN** the host rejects the batch before sending any command, preserving manual ownership

#### Scenario: A mute is still pending

- **WHEN** the engine declines a mute before the composer enables boost
- **THEN** the worker confirms the gate closure before applying the gain increase
- **AND** the end of a pass cannot acknowledge a declined setting or a gate opening waiting for correction
